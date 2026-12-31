//! Orbit-lifecycle, weapon-lock, docking, ship-helm-order and hold events
//! derived from live ship state.

use bevy::{platform::collections::HashSet, prelude::*};
use nova_events::prelude::*;
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;

/// How long a ship may be off the ring before its partial lap is written off.
///
/// ORBIT is a maneuver the autopilot FLIES, not a pose the ship holds. Leaving
/// `Hold` only means the velocity error grew past the hold band, and `Align`
/// and `Burn` are the correction that puts the ship back on the ring - so
/// dropping lap progress the moment `Hold` ends drops it for the autopilot
/// doing its job. Three quarters of a lap could go to one nudge, with nothing
/// on screen to say why, and the player would fly the same ring again and
/// again wondering what they were doing wrong.
///
/// The honest line between "correcting" and "gone" is TIME, not phase: long
/// enough to cover any correction the autopilot makes on the ring, short
/// enough that a ship knocked off it, or flown off it deliberately, starts its
/// lap again.
pub const ORBIT_LAP_GRACE_SECS: f32 = 5.0;

/// Last reported ORBIT state for one ship.
#[derive(Component, Clone, Debug, Reflect)]
#[reflect(Component)]
pub(crate) struct OrbitEcho {
    /// Well named by the active ORBIT maneuver.
    pub well: Entity,
    /// Scenario id retained so a despawned well can still produce an end edge.
    pub well_id: String,
    /// Whether stable station-keeping was last reported.
    pub stable: bool,
    /// Whether the ship has reached its ring and is banking lap progress.
    ///
    /// Raised by the first `Hold` and cleared only by a departure longer than
    /// [`ORBIT_LAP_GRACE_SECS`]. Counting has to start at the RING rather than
    /// at the verb: the insertion approach curves around the well and can
    /// sweep most of a revolution before the ship is on any ring at all.
    pub inserted: bool,
    /// Seconds the ship has been continuously outside `Hold`, zero while it
    /// holds. Measured against [`ORBIT_LAP_GRACE_SECS`].
    pub off_ring: f32,
    /// Previous unit direction from the well to the ship.
    pub previous_radial: Option<Vec3>,
    /// Net angular travel since the ring was reached or the last reported lap.
    pub angular_travel: f32,
}

/// An [`OrbitEcho`] in a save or a frozen sector: the well by its id, as no
/// `Entity` survives the despawn. A thaw puts it back unbound; the tracker
/// binds it to the well its ORBIT maneuver names when that well has the same
/// id, and fires no second `OnOrbitStart`.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct FrozenOrbitEcho {
    well_id: String,
    stable: bool,
    inserted: bool,
    off_ring: f32,
    previous_radial: Option<Vec3>,
    angular_travel: f32,
}

/// Capture `ship`'s reported ORBIT state, or `None` when it reports none.
pub fn freeze_orbit_echo(world: &World, ship: Entity) -> Option<FrozenOrbitEcho> {
    let echo = world.get::<OrbitEcho>(ship)?;
    Some(FrozenOrbitEcho {
        well_id: echo.well_id.clone(),
        stable: echo.stable,
        inserted: echo.inserted,
        off_ring: echo.off_ring,
        previous_radial: echo.previous_radial,
        angular_travel: echo.angular_travel,
    })
}

/// Put a frozen ORBIT state back on `ship`, unbound until the tracker meets
/// the well with its id (see [`FrozenOrbitEcho`]).
pub fn thaw_orbit_echo(ship: &mut EntityCommands, frozen: FrozenOrbitEcho) {
    ship.insert(OrbitEcho {
        well: Entity::PLACEHOLDER,
        well_id: frozen.well_id,
        stable: frozen.stable,
        inserted: frozen.inserted,
        off_ring: frozen.off_ring,
        previous_radial: frozen.previous_radial,
        angular_travel: frozen.angular_travel,
    });
}

fn orbit_radial(
    ship: Entity,
    well: Entity,
    q_transforms: &Query<&GlobalTransform>,
) -> Option<Vec3> {
    let ship_position = q_transforms.get(ship).ok()?.translation();
    let well_position = q_transforms.get(well).ok()?.translation();
    (ship_position - well_position).try_normalize()
}

fn orbit_info(
    well_id: &str,
    ship_id: &EntityId,
    ship_type_name: &EntityTypeName,
) -> OrbitEventInfo {
    OrbitEventInfo {
        id: well_id.to_string(),
        other_id: ship_id.0.clone(),
        other_type_name: ship_type_name.0.clone(),
    }
}

/// Emit edge-triggered ORBIT lifecycle events. Entering `Hold` is stable;
/// leaving `Hold` while ORBIT remains engaged is unstable. A surviving ship
/// that leaves ORBIT emits only end, not unstable followed by end. Despawned
/// ships use `OnDestroyed` and intentionally emit no orbit-end event.
///
/// Lap progress is tracked on a longer fuse than the stability label: it
/// starts at the ring, accumulates through every phase the autopilot flies
/// there, and is written off only by a departure outlasting
/// [`ORBIT_LAP_GRACE_SECS`].
#[expect(
    clippy::type_complexity,
    reason = "one query snapshots the complete orbit transition"
)]
pub(super) fn track_orbit_transitions(
    mut commands: Commands,
    time: Res<Time>,
    mut q_ships: Query<
        (
            Entity,
            &Autopilot,
            Option<&mut OrbitEcho>,
            &EntityId,
            &EntityTypeName,
        ),
        With<SpaceshipRootMarker>,
    >,
    q_ended: Query<
        (Entity, &OrbitEcho, &EntityId, &EntityTypeName),
        (With<SpaceshipRootMarker>, Without<Autopilot>),
    >,
    q_ids: Query<&EntityId>,
    q_transforms: Query<&GlobalTransform>,
) {
    for (ship, echo, ship_id, ship_type_name) in &q_ended {
        // A thawed echo waits for the maneuver a Load puts back after the
        // ship: the player's autopilot lands with its controls.
        if echo.well == Entity::PLACEHOLDER {
            continue;
        }
        commands.fire::<OnOrbitEndEvent>(orbit_info(&echo.well_id, ship_id, ship_type_name));
        commands.entity(ship).remove::<OrbitEcho>();
    }

    for (ship, autopilot, mut echo, ship_id, ship_type_name) in &mut q_ships {
        let AutopilotAction::Orbit { well, plan } = autopilot.action else {
            if let Some(echo) = echo {
                commands.fire::<OnOrbitEndEvent>(orbit_info(
                    &echo.well_id,
                    ship_id,
                    ship_type_name,
                ));
                commands.entity(ship).remove::<OrbitEcho>();
            }
            continue;
        };
        // Mission progress is gated on this one phase: every orbit event, and
        // so the whole First Shift orbit beat, hangs off it. A flight retune
        // that leaves the ring flown but never flips the phase stalls a chapter
        // with nothing on screen to say why, so nova_ship pins the phase as
        // reachable in planetoid-strength gravity
        // (`a_strong_well_orbit_reaches_the_hold_phase_the_scenario_layer_reads`).
        let stable = autopilot.phase == AutopilotPhase::Hold;
        // A thawed echo names its well by id: the same well is the same
        // orbit, reported before the save.
        if let Some(echo) = echo.as_mut() {
            if echo.well == Entity::PLACEHOLDER
                && q_ids.get(well).is_ok_and(|id| id.0 == echo.well_id)
            {
                echo.well = well;
            }
        }

        match echo {
            None => {
                let Ok(well_id) = q_ids.get(well) else {
                    continue;
                };
                let info = orbit_info(&well_id.0, ship_id, ship_type_name);
                commands.fire::<OnOrbitStartEvent>(info.clone());
                if stable {
                    commands.fire::<OnOrbitStableEvent>(info);
                }
                commands.entity(ship).insert(OrbitEcho {
                    well,
                    well_id: well_id.0.clone(),
                    stable,
                    inserted: stable,
                    off_ring: 0.0,
                    previous_radial: orbit_radial(ship, well, &q_transforms),
                    angular_travel: 0.0,
                });
            }
            Some(mut echo) if echo.well != well => {
                commands.fire::<OnOrbitEndEvent>(orbit_info(
                    &echo.well_id,
                    ship_id,
                    ship_type_name,
                ));
                let Ok(well_id) = q_ids.get(well) else {
                    commands.entity(ship).remove::<OrbitEcho>();
                    continue;
                };
                let info = orbit_info(&well_id.0, ship_id, ship_type_name);
                commands.fire::<OnOrbitStartEvent>(info.clone());
                if stable {
                    commands.fire::<OnOrbitStableEvent>(info);
                }
                echo.well = well;
                echo.well_id = well_id.0.clone();
                echo.stable = stable;
                echo.inserted = stable;
                echo.off_ring = 0.0;
                echo.previous_radial = orbit_radial(ship, well, &q_transforms);
                echo.angular_travel = 0.0;
            }
            Some(mut echo) => {
                if echo.stable != stable {
                    let info = orbit_info(&echo.well_id, ship_id, ship_type_name);
                    if stable {
                        commands.fire::<OnOrbitStableEvent>(info);
                    } else {
                        commands.fire::<OnOrbitUnstableEvent>(info);
                    }
                    echo.stable = stable;
                }

                // The stability LABEL is an edge; lap progress is not. Holding
                // puts the ship on the ring and keeps it there, and any other
                // phase is the autopilot flying it back, so the clock - not the
                // phase - decides when the ring was abandoned.
                if stable {
                    echo.off_ring = 0.0;
                    echo.inserted = true;
                } else {
                    echo.off_ring += time.delta_secs();
                    if echo.off_ring > ORBIT_LAP_GRACE_SECS {
                        echo.inserted = false;
                        echo.angular_travel = 0.0;
                    }
                }

                let radial = orbit_radial(ship, well, &q_transforms);
                if echo.inserted {
                    if let (Some(previous), Some(current), Some(plan)) =
                        (echo.previous_radial, radial, plan)
                    {
                        let signed_step = plan
                            .normal
                            .dot(previous.cross(current))
                            .atan2(previous.dot(current));
                        echo.angular_travel += signed_step;
                        if echo.angular_travel >= std::f32::consts::TAU {
                            commands.fire::<OnOrbitLapEvent>(orbit_info(
                                &echo.well_id,
                                ship_id,
                                ship_type_name,
                            ));
                            echo.angular_travel -= std::f32::consts::TAU;
                        }
                    }
                }
                echo.previous_radial = radial;
            }
        }
    }
}

/// Last reported target for one lock slot.
#[derive(Clone, Debug, Reflect)]
struct LockTargetEcho {
    entity: Entity,
    id: String,
}

/// Last reported player lock state.
#[derive(Component, Clone, Debug, Default, Reflect)]
#[reflect(Component)]
pub(crate) struct LockEcho {
    travel: Option<LockTargetEcho>,
    combat: Option<LockTargetEcho>,
    /// The body the reported GOTO flies to.
    destination: Option<Entity>,
}

fn lock_transition(
    echo: &mut Option<LockTargetEcho>,
    current: Option<Entity>,
    q_ids: &Query<&EntityId>,
) -> (Option<String>, Option<String>) {
    if echo.as_ref().map(|target| target.entity) == current {
        return (None, None);
    }

    let ended = echo.take().map(|target| target.id);
    let started = current
        .and_then(|entity| q_ids.get(entity).ok().map(|id| (entity, id.0.clone())))
        .map(|(entity, id)| {
            *echo = Some(LockTargetEcho {
                entity,
                id: id.clone(),
            });
            id
        });
    (ended, started)
}

/// Turn player-autopilot maneuvers into authored events: the start of a GOTO,
/// GOTO, STOP and MATCH completions, and `OnAutopilotCanceled` for an autopilot that
/// is gone with no completion. The flight layer reports only successful
/// terminal conditions, so a canceled maneuver, lost target, or disabled ship
/// cannot satisfy a scenario continuation.
///
/// `engaged` is the player ship whose autopilot was on at the last tick. It
/// names the ship, so a switch to another hull cancels nothing.
pub(super) fn track_player_autopilot(
    mut q_ships: Query<
        (
            Entity,
            Option<&PlayerAutopilotCompleted>,
            Option<&Autopilot>,
            Option<&mut LockEcho>,
            &EntityId,
            &EntityTypeName,
        ),
        With<PlayerSpaceshipMarker>,
    >,
    q_ids: Query<&EntityId>,
    mut engaged: Local<Option<Entity>>,
    mut commands: Commands,
) {
    let was_engaged = engaged.take();
    for (ship, completion, autopilot, echo, ship_id, ship_type_name) in &mut q_ships {
        let flying = autopilot.is_some();
        if flying {
            *engaged = Some(ship);
        }
        let destination = autopilot.and_then(|autopilot| match autopilot.action {
            AutopilotAction::Goto { target } => Some(target),
            _ => None,
        });
        if let Some(mut echo) = echo.filter(|echo| echo.destination != destination) {
            echo.destination = destination;
            if let Some(target_id) = destination.and_then(|target| q_ids.get(target).ok()) {
                commands.fire::<OnGotoStartEvent>(OnGotoCompleteEventInfo {
                    id: target_id.0.clone(),
                    other_id: ship_id.0.clone(),
                    other_type_name: ship_type_name.0.clone(),
                });
            }
        }
        let Some(completion) = completion else {
            if !flying && was_engaged == Some(ship) {
                commands.fire::<OnAutopilotCanceledEvent>(OnStopCompleteEventInfo {
                    id: ship_id.0.clone(),
                    type_name: ship_type_name.0.clone(),
                });
            }
            continue;
        };
        match completion.action {
            AutopilotAction::Stop => {
                commands.fire::<OnStopCompleteEvent>(OnStopCompleteEventInfo {
                    id: ship_id.0.clone(),
                    type_name: ship_type_name.0.clone(),
                });
            }
            AutopilotAction::Goto { target } => {
                if let Ok(target_id) = q_ids.get(target) {
                    commands.fire::<OnGotoCompleteEvent>(OnGotoCompleteEventInfo {
                        id: target_id.0.clone(),
                        other_id: ship_id.0.clone(),
                        other_type_name: ship_type_name.0.clone(),
                    });
                }
            }
            AutopilotAction::MatchTarget { target } => {
                if let Ok(target_id) = q_ids.get(target) {
                    commands.fire::<OnMatchCompleteEvent>(OnGotoCompleteEventInfo {
                        id: target_id.0.clone(),
                        other_id: ship_id.0.clone(),
                        other_type_name: ship_type_name.0.clone(),
                    });
                }
            }
            // None reports a scenario completion: a waypoint leg is the AI
            // patrol's own business, an orbit and a dock approach never
            // complete, and a held velocity is a state rather than an errand.
            AutopilotAction::GotoPos { .. }
            | AutopilotAction::Orbit { .. }
            | AutopilotAction::MatchVelocity { .. }
            | AutopilotAction::DockApproach { .. } => {}
        }
        commands.entity(ship).remove::<PlayerAutopilotCompleted>();
    }
}

fn lock_info(
    target_id: String,
    ship_id: &EntityId,
    ship_type_name: &EntityTypeName,
) -> LockEventInfo {
    LockEventInfo {
        id: target_id,
        other_id: ship_id.0.clone(),
        other_type_name: ship_type_name.0.clone(),
    }
}

/// Emit edge-triggered lock lifecycle events for the player ship. Target
/// switches emit end for the old target before start for the new target. AI
/// locks remain gameplay-internal and do not fire scenario events.
pub(super) fn track_player_locks(
    mut commands: Commands,
    mut q_ships: Query<
        (
            Entity,
            &TravelLock,
            &CombatLock,
            Option<&mut LockEcho>,
            &EntityId,
            &EntityTypeName,
        ),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
    q_ids: Query<&EntityId>,
) {
    for (ship, travel, combat, echo, ship_id, ship_type_name) in &mut q_ships {
        let Some(mut echo) = echo else {
            commands.entity(ship).insert(LockEcho::default());
            continue;
        };

        let (travel_end, travel_start) = lock_transition(&mut echo.travel, travel.0, &q_ids);
        if let Some(target_id) = travel_end {
            commands.fire::<OnTravelLockEndEvent>(lock_info(target_id, ship_id, ship_type_name));
        }
        if let Some(target_id) = travel_start {
            commands.fire::<OnTravelLockStartEvent>(lock_info(target_id, ship_id, ship_type_name));
        }

        let (combat_end, combat_start) = lock_transition(&mut echo.combat, combat.0, &q_ids);
        if let Some(target_id) = combat_end {
            commands.fire::<OnCombatLockEndEvent>(lock_info(target_id, ship_id, ship_type_name));
        }
        if let Some(target_id) = combat_start {
            commands.fire::<OnCombatLockStartEvent>(lock_info(target_id, ship_id, ship_type_name));
        }
    }
}

/// The docking connection one ship is holding, kept on BOTH hulls of a pair.
///
/// Both sides carry it, and the same payload, so a release still reports when
/// one hull is destroyed: the surviving echo names the pair in the roles it
/// docked in. It retains the payload rather than the two entities for exactly
/// that reason - the release edge has to name a partner that may already be
/// gone, the same reason [`OrbitEcho`] keeps its well's id.
#[derive(Component, Clone, Debug, Reflect)]
#[reflect(Component)]
pub(crate) struct DockEcho {
    /// Connection entity this echo reports.
    pub(crate) connection: Entity,
    /// The pair, in the roles it docked in.
    pub info: DockingEventInfo,
}

/// Emit the docking lifecycle from the live connections.
///
/// The edge source is the CONNECTION entity: `DOCK` builds exactly one per
/// pair and every way out of a dock - either pilot's verb, a shot-off port, a
/// dead ship - despawns that one entity.
/// Comparing the echoes against the live connections therefore reports each
/// capture and each release once, on every path, and `nova_ship` still knows
/// nothing about scenario events.
///
/// Both hulls echo one connection, so the release reports as long as ONE of
/// them is still there; a pair that dies whole reports only `OnDestroyed`,
/// the same silence area exit and orbit end keep for a despawned body. Two
/// surviving echoes are one release, not two, which is what `reported` holds.
///
/// A hull with no `EntityId` is not a scenario object and stays quiet, the
/// same silence the lock tracker keeps for an unnamed target.
pub(super) fn track_docking_transitions(
    mut commands: Commands,
    q_connections: Query<(Entity, &DockingConnection)>,
    q_echoes: Query<(Entity, &DockEcho)>,
    q_ships: Query<(&EntityId, &EntityTypeName)>,
) {
    let mut reported = HashSet::new();
    for (ship, echo) in &q_echoes {
        if q_connections.contains(echo.connection) {
            continue;
        }
        if reported.insert(echo.connection) {
            debug!("track_docking_transitions: {:?} let go", echo.connection);
            commands.fire::<OnUndockedEvent>(echo.info.clone());
        }
        commands.entity(ship).try_remove::<DockEcho>();
    }

    for (entity, connection) in &q_connections {
        let hulls = [connection.first_ship, connection.second_ship];
        if hulls.iter().any(|hull| {
            q_echoes
                .get(*hull)
                .is_ok_and(|(_, echo)| echo.connection == entity)
        }) {
            continue;
        }
        let Some(info) = docking_info(connection, |ship| q_ships.get(ship).ok()) else {
            continue;
        };
        debug!("track_docking_transitions: {entity:?} captured {info:?}");
        commands.fire::<OnDockedEvent>(info.clone());
        for hull in hulls {
            commands.entity(hull).try_insert(DockEcho {
                connection: entity,
                info: info.clone(),
            });
        }
    }
}

/// The payload of `connection`'s dock and release events, or `None` when
/// either hull is no scenario object (`ship` names none for it).
///
/// `first_ship` is the hull that issued `DOCK`, so it is the ACTING party and
/// the one it flew up to is the subject - the same passive-then-active shape
/// the area, orbit and lock payloads use.
fn docking_info<'a>(
    connection: &DockingConnection,
    ship: impl Fn(Entity) -> Option<(&'a EntityId, &'a EntityTypeName)>,
) -> Option<DockingEventInfo> {
    let (asking_id, asking_type_name) = ship(connection.first_ship)?;
    let (partner_id, partner_type_name) = ship(connection.second_ship)?;
    Some(DockingEventInfo {
        id: partner_id.0.clone(),
        type_name: partner_type_name.0.clone(),
        other_id: asking_id.0.clone(),
        other_type_name: asking_type_name.0.clone(),
    })
}

/// Mark the locks and the GOTO a Load restored on the player's ship as already
/// reported, so they fire no start: the saved run reported them. A release still
/// fires its end.
pub fn echo_restored_locks(world: &mut World, ship: Entity) {
    let target = |entity: Option<Entity>| {
        let entity = entity?;
        let id = world.get::<EntityId>(entity)?;
        Some(LockTargetEcho {
            entity,
            id: id.0.clone(),
        })
    };
    let echo = LockEcho {
        travel: target(world.get::<TravelLock>(ship).and_then(|lock| lock.0)),
        combat: target(world.get::<CombatLock>(ship).and_then(|lock| lock.0)),
        destination: world
            .get::<Autopilot>(ship)
            .and_then(|autopilot| match autopilot.action {
                AutopilotAction::Goto { target } => Some(target),
                _ => None,
            }),
    };
    let component = ComponentLockEcho(
        world
            .get::<ComponentLock>(ship)
            .and_then(|lock| lock.section),
    );
    world.entity_mut(ship).insert((echo, component));
}

/// Mark the dock a Load restored as already reported, so it fires no
/// `OnDocked` and, for a helm the player held, no `OnHelmTaken`: both were
/// reported before the save. Its release still
/// fires `OnUndocked`, as any dock's does.
///
/// # Panics
///
/// When `connection` is no live docking connection.
pub fn echo_restored_dock(world: &mut World, connection: Entity) {
    let record = *world
        .get::<DockingConnection>(connection)
        .unwrap_or_else(|| panic!("echo_restored_dock: {connection} is no docking connection"));
    world
        .entity_mut(connection)
        .insert(HelmEcho(held_helm(&record)));
    let Some(info) = docking_info(&record, |ship| {
        let hull = world.get_entity(ship).ok()?;
        hull.get::<EntityId>().zip(hull.get::<EntityTypeName>())
    }) else {
        return;
    };
    for hull in [record.first_ship, record.second_ship] {
        world.entity_mut(hull).insert(DockEcho {
            connection,
            info: info.clone(),
        });
    }
}

/// The ship whose helm the tracker last reported on this docking connection.
///
/// Sparse: a station's docking joints must stay in one table, or their solve
/// order depends on how the world made its tables. The tracker marks a joint
/// a moment after its dock, so a table component would part it from the
/// others.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Reflect)]
#[component(storage = "SparseSet")]
#[reflect(Component)]
pub(crate) struct HelmEcho(pub(crate) Option<Entity>);

/// The ship that holds `connection`'s helm. A living station's own helm is
/// nobody's: the player never took it.
fn held_helm(connection: &DockingConnection) -> Option<Entity> {
    match connection.helm {
        DockedHelmType::Held(ship) => Some(ship),
        DockedHelmType::Neutral | DockedHelmType::Station(_) => None,
    }
}

/// Emit `OnHelmTaken` and `OnHelmReleased` from the live connections. An
/// undock despawns the connection, so a helm that ends with its dock reports
/// `OnUndocked` alone.
pub(super) fn track_dock_helm(
    mut commands: Commands,
    q_connections: Query<(Entity, &DockingConnection, Option<&HelmEcho>)>,
    q_ships: Query<(&EntityId, &EntityTypeName)>,
) {
    for (entity, connection, echo) in &q_connections {
        let held = held_helm(connection);
        let reported = echo.and_then(|echo| echo.0);
        if echo.is_some() && held == reported {
            continue;
        }
        commands.entity(entity).try_insert(HelmEcho(held));
        let Some(pilot) = held.or(reported) else {
            continue;
        };
        let partner = if connection.first_ship == pilot {
            connection.second_ship
        } else {
            connection.first_ship
        };
        let (Ok((id, type_name)), Ok((other_id, other_type_name))) =
            (q_ships.get(partner), q_ships.get(pilot))
        else {
            continue;
        };
        let info = DockingEventInfo {
            id: id.0.clone(),
            type_name: type_name.0.clone(),
            other_id: other_id.0.clone(),
            other_type_name: other_type_name.0.clone(),
        };
        if held.is_some() {
            commands.fire::<OnHelmTakenEvent>(info);
        } else {
            commands.fire::<OnHelmReleasedEvent>(info);
        }
    }
}

/// The section the tracker last reported for the player's component lock.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(Component)]
pub(crate) struct ComponentLockEcho(Option<Entity>);

/// Emit `OnComponentLock` when the player's component lock moves to another
/// section of the combat target.
pub(super) fn track_component_lock(
    mut commands: Commands,
    mut q_ships: Query<
        (
            Entity,
            &CombatLock,
            &ComponentLock,
            Option<&mut ComponentLockEcho>,
            &EntityId,
            &EntityTypeName,
        ),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
    q_ids: Query<&EntityId>,
) {
    for (ship, combat, component, echo, ship_id, ship_type_name) in &mut q_ships {
        let Some(mut echo) = echo else {
            commands.entity(ship).insert(ComponentLockEcho::default());
            continue;
        };
        if echo.0 == component.section {
            continue;
        }
        echo.0 = component.section;
        let (Some(target), Some(section)) = (combat.0, component.section) else {
            continue;
        };
        let (Ok(target_id), Ok(section_id)) = (q_ids.get(target), q_ids.get(section)) else {
            continue;
        };
        commands.fire::<OnComponentLockEvent>(ComponentLockEventInfo {
            id: target_id.0.clone(),
            other_id: ship_id.0.clone(),
            other_type_name: ship_type_name.0.clone(),
            section: section_id.0.clone(),
        });
    }
}

/// Turn every unreported ship-order outcome into its scenario event.
///
/// The seam between the two layers. The flight layer decides WHAT happened -
/// an arrival, an AI breaking off, a well that stopped existing - and queues
/// it on the ship; this drains the queue and names each outcome in the
/// authored vocabulary. Nothing in `nova_ship` knows what a scenario event is,
/// and nothing here re-derives physics.
///
/// A queue rather than a per-frame comparison because outcomes are EDGES, and
/// several can land in one tick: a replacement order cancels the old one and
/// the new one can fail on the same tick it was installed. Draining preserves
/// the order they happened in, which is the order a chained beat expects.
pub(super) fn track_ship_order_reports(
    mut q_ships: Query<
        (&mut ShipOrderReports, &EntityId, &EntityTypeName),
        With<SpaceshipRootMarker>,
    >,
    mut commands: Commands,
) {
    for (mut reports, ship_id, ship_type_name) in &mut q_ships {
        if reports.0.is_empty() {
            continue;
        }
        for report in reports.0.drain(..) {
            debug!(
                "track_ship_order_reports: ship '{}' {:?} {:?} order '{}'",
                ship_id.0, report.outcome, report.kind, report.key
            );
            // One payload shape, five event kinds. The fields are named
            // identically across all five so a single `ShipOrder` filter
            // matches whichever a handler listens for, and the ordinary entity
            // filter still finds the ship.
            let order = report.key;
            let id = ship_id.0.clone();
            let type_name = ship_type_name.0.clone();
            let kind = report.kind;
            match report.outcome {
                ShipOrderOutcome::Complete => {
                    commands.fire::<OnShipOrderCompleteEvent>(OnShipOrderCompleteEventInfo {
                        order,
                        id,
                        type_name,
                        kind,
                    });
                }
                ShipOrderOutcome::Interrupted => {
                    commands.fire::<OnShipOrderInterruptedEvent>(OnShipOrderInterruptedEventInfo {
                        order,
                        id,
                        type_name,
                        kind,
                    });
                }
                ShipOrderOutcome::Resumed => {
                    commands.fire::<OnShipOrderResumedEvent>(OnShipOrderResumedEventInfo {
                        order,
                        id,
                        type_name,
                        kind,
                    });
                }
                ShipOrderOutcome::Canceled => {
                    commands.fire::<OnShipOrderCanceledEvent>(OnShipOrderCanceledEventInfo {
                        order,
                        id,
                        type_name,
                        kind,
                    });
                }
                ShipOrderOutcome::Failed => {
                    commands.fire::<OnShipOrderFailedEvent>(OnShipOrderFailedEventInfo {
                        order,
                        id,
                        type_name,
                        kind,
                    });
                }
            }
        }
    }
}

/// Drain every ship's [`ShipInventoryReports`] into the hold events: pickup,
/// jettison, trade, credits change, repair, rebuild, add, strip, store and
/// withdraw.
///
/// The intake pushes in the same fixed tick this drains, so a pickup reaches
/// its handler in the frame it happened; a pane pushes in `Update`, so a
/// trade, take, repair, rebuild, add, store or withdraw reaches its handler
/// on the next fixed tick. Draining
/// preserves the order the reports were queued in: a trade's two balance
/// moves fire before the trade itself, which queued last.
pub(crate) fn track_ship_inventory_reports(
    mut q_ships: Query<
        (&mut ShipInventoryReports, &EntityId, &EntityTypeName),
        With<SpaceshipRootMarker>,
    >,
    q_partners: Query<&EntityId, With<SpaceshipRootMarker>>,
    mut commands: Commands,
) {
    for (mut reports, ship_id, ship_type_name) in &mut q_ships {
        if reports.0.is_empty() {
            continue;
        }
        for report in reports.0.drain(..) {
            debug!(
                "track_ship_inventory_reports: ship '{}' {report:?}",
                ship_id.0
            );
            let id = ship_id.0.clone();
            let type_name = ship_type_name.0.clone();
            match report {
                ShipInventoryReport::PickedUp {
                    canister,
                    item,
                    count,
                } => {
                    commands.fire::<OnPickedUpEvent>(CargoEventInfo {
                        id,
                        type_name,
                        canister: canister.0,
                        item: item.to_string(),
                        count,
                    });
                }
                ShipInventoryReport::Jettisoned {
                    canister,
                    item,
                    count,
                } => {
                    commands.fire::<OnJettisonedEvent>(CargoEventInfo {
                        id,
                        type_name,
                        canister: canister.0,
                        item: item.to_string(),
                        count,
                    });
                }
                ShipInventoryReport::Traded {
                    partner,
                    trade,
                    item,
                    count,
                    price_cr,
                } => {
                    // The trader is the passive subject: a partner that lost
                    // its scenario id between the pane and this tick cannot be
                    // named, and a payload without `id` would match no filter
                    // and mislead a handler that reads it.
                    let Ok(partner_id) = q_partners.get(partner) else {
                        warn!(
                            "track_ship_inventory_reports: ship '{id}' traded with \
                             {partner:?}, which has no scenario id; OnTraded dropped"
                        );
                        continue;
                    };
                    commands.fire::<OnTradedEvent>(TradedEventInfo {
                        id: partner_id.0.clone(),
                        other_id: id,
                        other_type_name: type_name,
                        trade,
                        item: item.to_string(),
                        count,
                        price_cr,
                    });
                }
                ShipInventoryReport::CreditsChanged {
                    previous_cr,
                    current_cr,
                    cause,
                } => {
                    commands.fire::<OnCreditsChangedEvent>(CreditsChangedEventInfo {
                        id,
                        type_name,
                        previous_cr,
                        current_cr,
                        delta_cr: CreditsChangedEventInfo::delta(previous_cr, current_cr),
                        cause,
                    });
                }
                ShipInventoryReport::Repaired {
                    section,
                    item,
                    count,
                } => {
                    commands.fire::<OnRepairedEvent>(RepairedEventInfo {
                        id,
                        type_name,
                        section,
                        item: item.to_string(),
                        count,
                    });
                }
                ShipInventoryReport::Stored {
                    station,
                    item,
                    count,
                } => {
                    if let Some(info) =
                        storage_event_info(&q_partners, station, id, type_name, item, count)
                    {
                        commands.fire::<OnStoredEvent>(info);
                    }
                }
                ShipInventoryReport::Withdrawn {
                    station,
                    item,
                    count,
                } => {
                    if let Some(info) =
                        storage_event_info(&q_partners, station, id, type_name, item, count)
                    {
                        commands.fire::<OnWithdrawnEvent>(info);
                    }
                }
                ShipInventoryReport::Rebuilt {
                    section,
                    parts,
                    price_cr,
                } => {
                    commands.fire::<OnRebuiltEvent>(RebuiltEventInfo {
                        id,
                        type_name,
                        section,
                        parts: parts
                            .into_iter()
                            .map(|(item, count)| (item.to_string(), count))
                            .collect(),
                        price_cr,
                    });
                }
                ShipInventoryReport::Added {
                    section,
                    part,
                    at,
                    point,
                    parts,
                    price_cr,
                } => {
                    commands.fire::<OnAddedEvent>(AddedEventInfo {
                        id,
                        type_name,
                        section,
                        part,
                        at,
                        point,
                        parts: parts
                            .into_iter()
                            .map(|(item, count)| (item.to_string(), count))
                            .collect(),
                        price_cr,
                    });
                }
                ShipInventoryReport::EscortHired {
                    escort,
                    hull,
                    price_cr,
                } => {
                    commands.fire::<OnEscortHiredEvent>(EscortHiredEventInfo {
                        id,
                        type_name,
                        escort,
                        hull,
                        price_cr,
                    });
                }
                ShipInventoryReport::Stripped {
                    hull,
                    section,
                    parts,
                } => {
                    commands.fire::<OnStrippedEvent>(StrippedEventInfo {
                        id,
                        type_name,
                        hull,
                        section,
                        parts: parts
                            .into_iter()
                            .map(|(item, count)| (item.to_string(), count))
                            .collect(),
                    });
                }
                ShipInventoryReport::StationBought { station, price_cr } => {
                    commands.fire::<OnStationBoughtEvent>(StationBoughtEventInfo {
                        id,
                        type_name,
                        station,
                        price_cr,
                    });
                }
            }
        }
    }
}

/// The storage event payload for a Store or Withdraw `ship_id` made at
/// `station`, or `None` when the station has no scenario id. The station is
/// the passive subject, as the trader is for `OnTraded`: a payload without
/// `id` would match no filter and mislead a handler that reads it.
fn storage_event_info(
    q_partners: &Query<&EntityId, With<SpaceshipRootMarker>>,
    station: Entity,
    ship_id: String,
    ship_type_name: String,
    item: ItemDesignId,
    count: u32,
) -> Option<StorageEventInfo> {
    let Ok(station_id) = q_partners.get(station) else {
        warn!(
            "track_ship_inventory_reports: ship '{ship_id}' used the storage of {station:?}, \
             which has no scenario id; the storage event dropped"
        );
        return None;
    };
    Some(StorageEventInfo {
        id: station_id.0.clone(),
        other_id: ship_id,
        other_type_name: ship_type_name,
        item: item.to_string(),
        count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    /// Successful player completions preserve both sides of a GOTO and name a
    /// STOP by its ship. Scenario handlers can therefore retire a target only
    /// after the physical maneuver has stopped using it.
    #[test]
    fn player_autopilot_completions_fire_targeted_goto_and_stop_events() {
        use nova_events::prelude::{EventHandler, GameEventsPlugin};
        use nova_gameplay::prelude::GameObjectives;

        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<GameObjectives>();
        app.add_systems(Update, track_player_autopilot);

        let set_seen = |key: &str| {
            EventActionConfig::VariableSet(VariableSetActionConfig {
                key: key.to_string(),
                expression: VariableExpressionNode::new_term(VariableTermNode::new_factor(
                    VariableFactorNode::new_literal(VariableLiteral::Number(1.0)),
                )),
            })
        };
        let mut goto = EventHandler::<NovaEventWorld>::from(EventConfig::OnGotoComplete);
        goto.add_filter(EventFilterConfig::Entity(EntityFilterConfig {
            id: Some("mark".to_string()),
            other_id: Some("cutter".to_string()),
            ..default()
        }));
        goto.add_action(set_seen("goto_seen"));
        app.world_mut().spawn(goto);

        let mut stop = EventHandler::<NovaEventWorld>::from(EventConfig::OnStopComplete);
        stop.add_filter(EventFilterConfig::Entity(EntityFilterConfig {
            id: Some("cutter".to_string()),
            ..default()
        }));
        stop.add_action(set_seen("stop_seen"));
        app.world_mut().spawn(stop);

        for key in ["goto_seen", "stop_seen"] {
            app.world_mut()
                .resource_mut::<NovaEventWorld>()
                .insert_variable(key.to_string(), VariableLiteral::Number(0.0));
        }

        let cutter = app
            .world_mut()
            .spawn((
                PlayerSpaceshipMarker,
                EntityId::new("cutter"),
                EntityTypeName::new(SPACESHIP_TYPE_NAME),
            ))
            .id();
        let mark = app.world_mut().spawn(EntityId::new("mark")).id();
        app.update();

        app.world_mut()
            .entity_mut(cutter)
            .insert(PlayerAutopilotCompleted {
                action: AutopilotAction::Goto { target: mark },
            });
        app.update();
        app.update();
        app.world_mut()
            .entity_mut(cutter)
            .insert(PlayerAutopilotCompleted {
                action: AutopilotAction::Stop,
            });
        app.update();
        app.update();

        let value = |key| {
            app.world()
                .resource::<NovaEventWorld>()
                .get_variable(key)
                .cloned()
        };
        assert_eq!(value("goto_seen"), Some(VariableLiteral::Number(1.0)));
        assert_eq!(value("stop_seen"), Some(VariableLiteral::Number(1.0)));
    }

    /// A GOTO reports its start once, again after a cancel or for another
    /// target, and not when a Load puts it back.
    #[test]
    fn a_goto_fires_one_start_for_each_target_and_none_after_a_load() {
        use nova_events::prelude::GameEventsPlugin;
        use nova_gameplay::prelude::GameObjectives;

        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<GameObjectives>();
        app.add_systems(Update, track_player_autopilot);
        edge_counter(&mut app, EventConfig::OnGotoStart, "started");

        let [near, far] = ["near", "far"].map(|id| app.world_mut().spawn(EntityId::new(id)).id());
        let goto = |target| Autopilot::engage(AutopilotAction::Goto { target });
        let cutter = app
            .world_mut()
            .spawn((
                PlayerSpaceshipMarker,
                EntityId::new("cutter"),
                EntityTypeName::new(SPACESHIP_TYPE_NAME),
                LockEcho::default(),
            ))
            .id();
        let mut starts_after = |change: Option<Autopilot>| {
            match change {
                Some(autopilot) => app.world_mut().entity_mut(cutter).insert(autopilot),
                None => app.world_mut().entity_mut(cutter).remove::<Autopilot>(),
            };
            for _ in 0..3 {
                app.update();
            }
            edge_count(&app, "started")
        };
        assert_eq!(starts_after(Some(goto(near))), 1.0, "a new GOTO");
        assert_eq!(starts_after(Some(goto(near))), 1.0, "the same GOTO");
        assert_eq!(starts_after(Some(goto(far))), 2.0, "another target");
        assert_eq!(starts_after(None), 2.0, "a cancel");
        assert_eq!(starts_after(Some(goto(far))), 3.0, "on again");
        assert_eq!(
            starts_after(Some(Autopilot::engage(AutopilotAction::Stop))),
            3.0,
            "a STOP"
        );

        let loaded = app
            .world_mut()
            .spawn((
                PlayerSpaceshipMarker,
                EntityId::new("loaded"),
                EntityTypeName::new(SPACESHIP_TYPE_NAME),
                goto(near),
            ))
            .id();
        echo_restored_locks(app.world_mut(), loaded);
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(edge_count(&app, "started"), 3.0, "a restored GOTO");
    }

    /// An autopilot that is gone reports one cancel, and one that completed or
    /// changed to another maneuver reports none.
    #[test]
    fn only_an_autopilot_that_ends_early_fires_the_canceled_event() {
        use nova_events::prelude::{EventHandler, GameEventsPlugin};
        use nova_gameplay::prelude::GameObjectives;

        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<GameObjectives>();
        app.add_systems(Update, track_player_autopilot);

        let mut canceled = EventHandler::<NovaEventWorld>::from(EventConfig::OnAutopilotCanceled);
        canceled.add_filter(EventFilterConfig::Entity(EntityFilterConfig {
            id: Some("cutter".to_string()),
            ..default()
        }));
        canceled.add_action(EventActionConfig::VariableSet(VariableSetActionConfig {
            key: "canceled".to_string(),
            expression: "canceled + 1".parse().expect("the count parses"),
        }));
        app.world_mut().spawn(canceled);
        app.world_mut()
            .resource_mut::<NovaEventWorld>()
            .insert_variable("canceled".to_string(), VariableLiteral::Number(0.0));
        let count = |app: &App| {
            app.world()
                .resource::<NovaEventWorld>()
                .get_variable("canceled")
                .cloned()
        };
        let settle = |app: &mut App| {
            for _ in 0..3 {
                app.update();
            }
        };

        let mark = app.world_mut().spawn(EntityId::new("mark")).id();
        let goto = AutopilotAction::Goto { target: mark };
        let cutter = app
            .world_mut()
            .spawn((
                PlayerSpaceshipMarker,
                EntityId::new("cutter"),
                EntityTypeName::new(SPACESHIP_TYPE_NAME),
            ))
            .id();
        settle(&mut app);
        assert_eq!(count(&app), Some(VariableLiteral::Number(0.0)), "never on");

        app.world_mut()
            .entity_mut(cutter)
            .insert(Autopilot::engage(goto));
        settle(&mut app);
        app.world_mut()
            .entity_mut(cutter)
            .insert(Autopilot::engage(AutopilotAction::Stop));
        settle(&mut app);
        app.world_mut()
            .entity_mut(cutter)
            .insert(PlayerAutopilotCompleted {
                action: AutopilotAction::Stop,
            })
            .remove::<Autopilot>();
        settle(&mut app);
        assert_eq!(
            count(&app),
            Some(VariableLiteral::Number(0.0)),
            "changed, then completed"
        );

        app.world_mut()
            .entity_mut(cutter)
            .insert(Autopilot::engage(goto));
        settle(&mut app);
        app.world_mut().entity_mut(cutter).remove::<Autopilot>();
        settle(&mut app);
        assert_eq!(count(&app), Some(VariableLiteral::Number(1.0)), "canceled");
    }

    /// Each queued outcome fires ONCE, under its own key, as its own event
    /// kind. The `ShipOrder` filter is what a waiting beat matches it with, so
    /// the test gates on one - and the filter must be able to tell a
    /// completion from a cancellation of the same order.
    #[test]
    fn every_order_outcome_fires_its_own_event_once_under_its_key() {
        use nova_events::prelude::{EventHandler, GameEventsPlugin};
        use nova_gameplay::prelude::{GameObjectives, SpaceshipRootMarker};
        use nova_ship::prelude::{ShipOrderOutcome, ShipOrderReport, ShipOrderReports};

        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<GameObjectives>();
        app.add_systems(Update, track_ship_order_reports);

        // One counter per lifecycle event, each behind the `ShipOrder` filter
        // a beat waiting on that order would use.
        let counters = [
            (EventConfig::OnShipOrderComplete, "complete"),
            (EventConfig::OnShipOrderInterrupted, "interrupted"),
            (EventConfig::OnShipOrderResumed, "resumed"),
            (EventConfig::OnShipOrderCanceled, "canceled"),
            (EventConfig::OnShipOrderFailed, "failed"),
        ];
        for (event, key) in counters {
            let mut handler = EventHandler::<NovaEventWorld>::from(event);
            handler.add_filter(EventFilterConfig::ShipOrder(ShipOrderFilterConfig {
                order: Some("approach".to_string()),
                ship: Some("warship".to_string()),
                kind: Some(ShipOrderKind::Move),
            }));
            handler.add_action(EventActionConfig::VariableSet(VariableSetActionConfig {
                key: key.to_string(),
                expression: VariableExpressionNode::new_add(
                    VariableTermNode::new_factor(VariableFactorNode::new_name(key)),
                    VariableExpressionNode::new_term(VariableTermNode::new_factor(
                        VariableFactorNode::new_literal(VariableLiteral::Number(1.0)),
                    )),
                ),
            }));
            app.world_mut().spawn(handler);
            app.world_mut()
                .resource_mut::<NovaEventWorld>()
                .insert_variable(key.to_string(), VariableLiteral::Number(0.0));
        }
        let count =
            |app: &App, key: &str| match app.world().resource::<NovaEventWorld>().get_variable(key)
            {
                Some(VariableLiteral::Number(value)) => *value,
                other => panic!("{key} count missing: {other:?}"),
            };
        let settle = |app: &mut App| {
            app.update();
            app.update();
        };

        let ship = app
            .world_mut()
            .spawn((
                SpaceshipRootMarker,
                EntityId::new("warship"),
                EntityTypeName::new(SPACESHIP_TYPE_NAME),
                ShipOrderReports::default(),
            ))
            .id();

        settle(&mut app);
        for (_, key) in counters {
            assert_eq!(
                count(&app, key),
                0.0,
                "an empty queue fires nothing ({key})"
            );
        }

        let queue = |app: &mut App, outcome: ShipOrderOutcome| {
            app.world_mut()
                .get_mut::<ShipOrderReports>(ship)
                .expect("the ship carries a report queue")
                .0
                .push(ShipOrderReport {
                    key: "approach".to_string(),
                    kind: ShipOrderKind::Move,
                    outcome,
                });
        };

        // The whole interruptible life of one order, in the order it happens.
        queue(&mut app, ShipOrderOutcome::Interrupted);
        queue(&mut app, ShipOrderOutcome::Resumed);
        settle(&mut app);
        assert_eq!(count(&app, "interrupted"), 1.0);
        assert_eq!(count(&app, "resumed"), 1.0);
        assert_eq!(
            count(&app, "complete"),
            0.0,
            "an interruption is not a completion"
        );

        queue(&mut app, ShipOrderOutcome::Complete);
        settle(&mut app);
        assert_eq!(count(&app, "complete"), 1.0);

        settle(&mut app);
        assert_eq!(
            count(&app, "complete"),
            1.0,
            "a drained queue does not re-report"
        );

        queue(&mut app, ShipOrderOutcome::Canceled);
        queue(&mut app, ShipOrderOutcome::Failed);
        settle(&mut app);
        assert_eq!(count(&app, "canceled"), 1.0);
        assert_eq!(count(&app, "failed"), 1.0);
        assert_eq!(
            count(&app, "complete"),
            1.0,
            "and none of them woke the completion beat"
        );
    }

    /// The `ShipOrder` filter separates two orders on the SAME ship by key: a
    /// beat waiting for the approach must not fire on the bore's completion.
    #[test]
    fn an_outcome_only_wakes_the_beat_waiting_on_its_own_key() {
        use nova_events::prelude::{EventHandler, GameEventsPlugin};
        use nova_gameplay::prelude::{GameObjectives, SpaceshipRootMarker};
        use nova_ship::prelude::{ShipOrderOutcome, ShipOrderReport, ShipOrderReports};

        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<GameObjectives>();
        app.add_systems(Update, track_ship_order_reports);

        for key in ["approach", "bore"] {
            let mut handler =
                EventHandler::<NovaEventWorld>::from(EventConfig::OnShipOrderComplete);
            handler.add_filter(EventFilterConfig::ShipOrder(ShipOrderFilterConfig {
                order: Some(key.to_string()),
                ..default()
            }));
            handler.add_action(EventActionConfig::VariableSet(VariableSetActionConfig {
                key: key.to_string(),
                expression: VariableExpressionNode::new_term(VariableTermNode::new_factor(
                    VariableFactorNode::new_literal(VariableLiteral::Number(1.0)),
                )),
            }));
            app.world_mut().spawn(handler);
            app.world_mut()
                .resource_mut::<NovaEventWorld>()
                .insert_variable(key.to_string(), VariableLiteral::Number(0.0));
        }
        let count =
            |app: &App, key: &str| match app.world().resource::<NovaEventWorld>().get_variable(key)
            {
                Some(VariableLiteral::Number(value)) => *value,
                other => panic!("{key} count missing: {other:?}"),
            };

        app.world_mut().spawn((
            SpaceshipRootMarker,
            EntityId::new("warship"),
            EntityTypeName::new(SPACESHIP_TYPE_NAME),
            ShipOrderReports(vec![ShipOrderReport {
                key: "bore".to_string(),
                kind: ShipOrderKind::Align,
                outcome: ShipOrderOutcome::Complete,
            }]),
        ));

        app.update();
        app.update();
        assert_eq!(count(&app, "bore"), 1.0, "the bore's beat hears it");
        assert_eq!(
            count(&app, "approach"),
            0.0,
            "and the approach's beat does not"
        );
    }

    /// ORBIT events report each state edge once, including ordered well switches.
    #[test]
    fn orbit_lifecycle_events_are_edge_triggered() {
        use nova_events::prelude::{EventHandler, GameEventsPlugin};
        use nova_gameplay::prelude::{GameObjectives, SpaceshipRootMarker};
        use nova_ship::prelude::{Autopilot, AutopilotAction, AutopilotPhase};

        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<GameObjectives>();
        app.add_systems(Update, track_orbit_transitions);

        fn count_handler(event: EventConfig, key: &str) -> EventHandler<NovaEventWorld> {
            let mut handler = EventHandler::<NovaEventWorld>::from(event);
            handler.add_action(EventActionConfig::VariableSet(VariableSetActionConfig {
                key: key.to_string(),
                expression: VariableExpressionNode::new_add(
                    VariableTermNode::new_factor(VariableFactorNode::new_name(key)),
                    VariableExpressionNode::new_term(VariableTermNode::new_factor(
                        VariableFactorNode::new_literal(VariableLiteral::Number(1.0)),
                    )),
                ),
            }));
            handler
        }
        for (event, key) in [
            (EventConfig::OnOrbitStart, "start"),
            (EventConfig::OnOrbitStable, "stable"),
            (EventConfig::OnOrbitUnstable, "unstable"),
            (EventConfig::OnOrbitEnd, "end"),
        ] {
            app.world_mut().spawn(count_handler(event, key));
            app.world_mut()
                .resource_mut::<NovaEventWorld>()
                .insert_variable(key.to_string(), VariableLiteral::Number(0.0));
        }
        let mut order_start = EventHandler::<NovaEventWorld>::from(EventConfig::OnOrbitStart);
        order_start.add_action(EventActionConfig::VariableSet(VariableSetActionConfig {
            key: "order".to_string(),
            expression: VariableExpressionNode::new_add(
                VariableTermNode::new_factor(VariableFactorNode::new_name("order")),
                VariableExpressionNode::new_term(VariableTermNode::new_factor(
                    VariableFactorNode::new_literal(VariableLiteral::String("S".to_string())),
                )),
            ),
        }));
        app.world_mut().spawn(order_start);
        let mut order_end = EventHandler::<NovaEventWorld>::from(EventConfig::OnOrbitEnd);
        order_end.add_action(EventActionConfig::VariableSet(VariableSetActionConfig {
            key: "order".to_string(),
            expression: VariableExpressionNode::new_add(
                VariableTermNode::new_factor(VariableFactorNode::new_name("order")),
                VariableExpressionNode::new_term(VariableTermNode::new_factor(
                    VariableFactorNode::new_literal(VariableLiteral::String("E".to_string())),
                )),
            ),
        }));
        app.world_mut().spawn(order_end);
        app.world_mut()
            .resource_mut::<NovaEventWorld>()
            .insert_variable("order".to_string(), VariableLiteral::String(String::new()));
        let counts = |app: &App| {
            let world = app.world().resource::<NovaEventWorld>();
            let n = |key| match world.get_variable(key) {
                Some(VariableLiteral::Number(value)) => *value,
                other => panic!("{key} count missing: {other:?}"),
            };
            (n("start"), n("stable"), n("unstable"), n("end"))
        };
        let settle = |app: &mut App| {
            app.update();
            app.update();
        };

        let old_well = app.world_mut().spawn(EntityId::new("old_well")).id();
        let new_well = app.world_mut().spawn(EntityId::new("new_well")).id();
        let ship = app
            .world_mut()
            .spawn((
                SpaceshipRootMarker,
                EntityId::new("player"),
                EntityTypeName::new(SPACESHIP_TYPE_NAME),
                Autopilot::engage(AutopilotAction::Orbit {
                    well: old_well,
                    plan: None,
                }),
            ))
            .id();
        settle(&mut app);
        assert_eq!(counts(&app), (1.0, 0.0, 0.0, 0.0));

        app.world_mut().get_mut::<Autopilot>(ship).unwrap().phase = AutopilotPhase::Hold;
        settle(&mut app);
        assert_eq!(counts(&app), (1.0, 1.0, 0.0, 0.0));

        app.world_mut().get_mut::<Autopilot>(ship).unwrap().phase = AutopilotPhase::Burn;
        settle(&mut app);
        assert_eq!(counts(&app), (1.0, 1.0, 1.0, 0.0));

        app.world_mut().get_mut::<Autopilot>(ship).unwrap().phase = AutopilotPhase::Hold;
        settle(&mut app);
        assert_eq!(counts(&app), (1.0, 2.0, 1.0, 0.0));

        app.world_mut().get_mut::<Autopilot>(ship).unwrap().action = AutopilotAction::Orbit {
            well: new_well,
            plan: None,
        };
        settle(&mut app);
        assert_eq!(
            counts(&app),
            (2.0, 3.0, 1.0, 1.0),
            "switch emits end-old, start-new, stable-new"
        );
        assert_eq!(
            app.world()
                .resource::<NovaEventWorld>()
                .get_variable("order"),
            Some(&VariableLiteral::String("SES".to_string())),
            "well switch queues end-old before start-new"
        );

        app.world_mut().entity_mut(new_well).despawn();
        app.world_mut().entity_mut(ship).remove::<Autopilot>();
        settle(&mut app);
        assert_eq!(
            counts(&app),
            (2.0, 3.0, 1.0, 2.0),
            "losing a well ends a stable orbit without an unstable edge"
        );
    }

    /// A lap is net angular travel in the planned direction, not elapsed time.
    #[test]
    fn orbit_lap_fires_after_one_stable_revolution() {
        use nova_events::prelude::{EventHandler, GameEventsPlugin};
        use nova_gameplay::prelude::{GameObjectives, SpaceshipRootMarker};
        use nova_ship::prelude::{Autopilot, AutopilotAction, AutopilotPhase, OrbitPlan};

        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<GameObjectives>();
        app.add_systems(Update, track_orbit_transitions);

        let mut handler = EventHandler::<NovaEventWorld>::from(EventConfig::OnOrbitLap);
        handler.add_action(EventActionConfig::VariableSet(VariableSetActionConfig {
            key: "lap".to_string(),
            expression: VariableExpressionNode::new_add(
                VariableTermNode::new_factor(VariableFactorNode::new_name("lap")),
                VariableExpressionNode::new_term(VariableTermNode::new_factor(
                    VariableFactorNode::new_literal(VariableLiteral::Number(1.0)),
                )),
            ),
        }));
        app.world_mut().spawn(handler);
        app.world_mut()
            .resource_mut::<NovaEventWorld>()
            .insert_variable("lap".to_string(), VariableLiteral::Number(0.0));

        let well = app
            .world_mut()
            .spawn((
                EntityId::new("well"),
                GlobalTransform::from_translation(Vec3::ZERO),
            ))
            .id();
        let mut autopilot = Autopilot::engage(AutopilotAction::Orbit {
            well,
            plan: Some(OrbitPlan {
                radius: 1.0,
                normal: Vec3::Z,
            }),
        });
        autopilot.phase = AutopilotPhase::Hold;
        let ship = app
            .world_mut()
            .spawn((
                SpaceshipRootMarker,
                EntityId::new("ship"),
                EntityTypeName::new(SPACESHIP_TYPE_NAME),
                GlobalTransform::from_translation(Vec3::X),
                autopilot,
            ))
            .id();
        app.update();
        app.update();

        for radial in [Vec3::NEG_Y, Vec3::X] {
            app.world_mut()
                .entity_mut(ship)
                .insert(GlobalTransform::from_translation(radial));
            app.update();
            app.update();
        }
        assert_eq!(
            app.world().resource::<NovaEventWorld>().get_variable("lap"),
            Some(&VariableLiteral::Number(0.0)),
            "backtracking and retracing an arc are zero net travel"
        );

        for radial in [Vec3::Y, Vec3::NEG_X, Vec3::NEG_Y] {
            app.world_mut()
                .entity_mut(ship)
                .insert(GlobalTransform::from_translation(radial));
            app.update();
            app.update();
        }
        assert_eq!(
            app.world().resource::<NovaEventWorld>().get_variable("lap"),
            Some(&VariableLiteral::Number(0.0)),
            "three quarters of a real orbit do not complete the lap"
        );

        app.world_mut()
            .entity_mut(ship)
            .insert(GlobalTransform::from_translation(Vec3::X));
        app.update();
        app.update();
        assert_eq!(
            app.world().resource::<NovaEventWorld>().get_variable("lap"),
            Some(&VariableLiteral::Number(1.0))
        );
    }

    /// Seconds of tracker clock one [`LapRig`] tick advances.
    const TICK_SECS: f32 = 0.1;
    /// Ticks per revolution. A lap therefore takes 36 s, so
    /// [`ORBIT_LAP_GRACE_SECS`] is a seventh of one - roughly the proportion a
    /// real orbit has, and the reason the grace can be generous about a
    /// correction without ever covering a whole lap.
    const TICKS_PER_LAP: u32 = 360;
    /// Enough ticks to pass TAU from a standing start. One more than
    /// [`TICKS_PER_LAP`] because the tick that creates the echo has no
    /// previous radial to measure an arc against, plus slack that is nowhere
    /// near a second lap.
    const TICKS_TO_CLOSE_A_LAP: u32 = TICKS_PER_LAP + 10;

    /// One ship flying one ring around one well, on a clock the TEST owns:
    /// every tick advances the tracker by exactly [`TICK_SECS`] and the ship
    /// by one step of arc, whatever the wall clock did.
    struct LapRig {
        app: App,
        ship: Entity,
        flown: u32,
    }

    impl LapRig {
        fn new() -> Self {
            use nova_events::prelude::{EventHandler, GameEventsPlugin};
            use nova_gameplay::prelude::{GameObjectives, SpaceshipRootMarker};
            use nova_ship::prelude::{Autopilot, AutopilotAction, OrbitPlan};

            let mut app = App::new();
            app.add_plugins(MinimalPlugins);
            app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
            app.init_resource::<NovaEventWorld>();
            app.init_resource::<GameObjectives>();
            // A test measured in seconds off the ring cannot read the wall
            // clock. `ManualDuration` is the only lever that survives the
            // frame: writing the generic `Time` directly is undone when
            // `RunFixedMainLoop` restores it between `PreUpdate` and `Update`.
            app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_secs_f32(TICK_SECS),
            ));
            app.add_systems(Update, track_orbit_transitions);

            let mut handler = EventHandler::<NovaEventWorld>::from(EventConfig::OnOrbitLap);
            handler.add_action(EventActionConfig::VariableSet(VariableSetActionConfig {
                key: "lap".to_string(),
                expression: VariableExpressionNode::new_add(
                    VariableTermNode::new_factor(VariableFactorNode::new_name("lap")),
                    VariableExpressionNode::new_term(VariableTermNode::new_factor(
                        VariableFactorNode::new_literal(VariableLiteral::Number(1.0)),
                    )),
                ),
            }));
            app.world_mut().spawn(handler);
            app.world_mut()
                .resource_mut::<NovaEventWorld>()
                .insert_variable("lap".to_string(), VariableLiteral::Number(0.0));

            let well = app
                .world_mut()
                .spawn((
                    EntityId::new("well"),
                    GlobalTransform::from_translation(Vec3::ZERO),
                ))
                .id();
            let ship = app
                .world_mut()
                .spawn((
                    SpaceshipRootMarker,
                    EntityId::new("ship"),
                    EntityTypeName::new(SPACESHIP_TYPE_NAME),
                    GlobalTransform::from_translation(Vec3::X),
                    Autopilot::engage(AutopilotAction::Orbit {
                        well,
                        plan: Some(OrbitPlan {
                            radius: 1.0,
                            normal: Vec3::Y,
                        }),
                    }),
                ))
                .id();
            // The first update carries a zero delta and only opens the echo;
            // the ring is flown from the second onward.
            app.update();
            Self {
                app,
                ship,
                flown: 0,
            }
        }

        /// Fly `ticks` more of the ring in `phase`, in the plan's travel
        /// direction. The ship keeps going round whatever the phase says -
        /// that is the point: `Align` and `Burn` here are the autopilot
        /// correcting ON the ring, not the ship leaving it.
        fn fly(&mut self, phase: nova_ship::prelude::AutopilotPhase, ticks: u32) {
            use nova_ship::prelude::Autopilot;

            for _ in 0..ticks {
                self.app
                    .world_mut()
                    .get_mut::<Autopilot>(self.ship)
                    .unwrap()
                    .phase = phase;
                self.flown += 1;
                let theta = std::f32::consts::TAU * f32::from(u16::try_from(self.flown).unwrap())
                    / f32::from(u16::try_from(TICKS_PER_LAP).unwrap());
                self.app.world_mut().entity_mut(self.ship).insert(
                    GlobalTransform::from_translation(Vec3::new(theta.cos(), 0.0, -theta.sin())),
                );
                self.app.update();
            }
        }

        /// Laps reported so far. Settles the two frames the event queue needs
        /// to hand the last tick's fire to its handler.
        fn laps(&mut self) -> f64 {
            self.app.update();
            self.app.update();
            match self
                .app
                .world()
                .resource::<NovaEventWorld>()
                .get_variable("lap")
            {
                Some(VariableLiteral::Number(laps)) => *laps,
                other => panic!("lap count missing: {other:?}"),
            }
        }
    }

    /// A correction does not cost the lap. Leaving `Hold` only means the
    /// velocity error grew past the hold band; the autopilot is still flying
    /// the ring, and it is back inside the band well within
    /// [`ORBIT_LAP_GRACE_SECS`]. Zeroing progress there loses three quarters of
    /// a revolution to one nudge, with nothing on screen to say why, and the
    /// player flies the same ring again wondering what they did wrong.
    #[test]
    fn a_correction_burn_on_the_ring_does_not_erase_the_lap() {
        use nova_ship::prelude::AutopilotPhase;

        let mut rig = LapRig::new();
        rig.fly(AutopilotPhase::Hold, 270);
        // Two seconds off the band, comfortably inside the grace.
        rig.fly(AutopilotPhase::Burn, 20);
        rig.fly(AutopilotPhase::Hold, TICKS_TO_CLOSE_A_LAP - 290);
        assert_eq!(
            rig.laps(),
            1.0,
            "the ring was flown once; a mid-lap correction is not a new lap"
        );
    }

    /// A ship that actually leaves the ring starts again. The grace is a
    /// correction budget, not an amnesty: past [`ORBIT_LAP_GRACE_SECS`] the
    /// partial lap is written off and only a return to `Hold` starts banking
    /// again, so `OnOrbitLap` keeps meaning a lap OF THE ORBIT.
    ///
    /// Reads as a real assertion only because
    /// `a_correction_burn_on_the_ring_does_not_erase_the_lap` proves this rig
    /// can report a lap at all.
    #[test]
    fn a_ship_that_leaves_the_ring_for_longer_than_the_grace_starts_its_lap_again() {
        use nova_ship::prelude::AutopilotPhase;

        let mut rig = LapRig::new();
        rig.fly(AutopilotPhase::Hold, 270);
        // Ten seconds away: twice the grace, so the ring counts as abandoned.
        rig.fly(AutopilotPhase::Align, 100);
        assert_eq!(rig.laps(), 0.0, "the departure landed inside the lap");
        rig.fly(AutopilotPhase::Hold, 300);
        assert_eq!(
            rig.laps(),
            0.0,
            "progress restarted at the ring, so five sixths of a lap is not one"
        );
    }

    /// Counting starts at the RING, not at the verb. An insertion curves
    /// around the well and can sweep a whole revolution before the ship is on
    /// any ring at all; banking that would complete a lap objective for flying
    /// TO the planetoid.
    #[test]
    fn the_approach_to_the_ring_banks_no_lap_progress() {
        use nova_ship::prelude::AutopilotPhase;

        let mut rig = LapRig::new();
        rig.fly(AutopilotPhase::Align, TICKS_TO_CLOSE_A_LAP);
        assert_eq!(
            rig.laps(),
            0.0,
            "a full revolution flown while still reaching for the ring is not a lap"
        );
        rig.fly(AutopilotPhase::Hold, TICKS_TO_CLOSE_A_LAP);
        assert_eq!(
            rig.laps(),
            1.0,
            "the first lap is the first one on the ring"
        );
    }

    /// Destruction has its own event and does not synthesize an orbit end.
    #[test]
    fn destroyed_orbiting_ship_does_not_emit_orbit_end() {
        use nova_events::prelude::{EventHandler, GameEventsPlugin};
        use nova_gameplay::prelude::{GameObjectives, SpaceshipRootMarker};
        use nova_ship::prelude::{Autopilot, AutopilotAction};

        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<GameObjectives>();
        app.add_systems(Update, track_orbit_transitions);
        let mut handler = EventHandler::<NovaEventWorld>::from(EventConfig::OnOrbitEnd);
        handler.add_action(EventActionConfig::VariableSet(VariableSetActionConfig {
            key: "ended".to_string(),
            expression: VariableExpressionNode::new_term(VariableTermNode::new_factor(
                VariableFactorNode::new_literal(VariableLiteral::Boolean(true)),
            )),
        }));
        app.world_mut().spawn(handler);
        let well = app.world_mut().spawn(EntityId::new("well")).id();
        let ship = app
            .world_mut()
            .spawn((
                SpaceshipRootMarker,
                EntityId::new("ship"),
                EntityTypeName::new(SPACESHIP_TYPE_NAME),
                Autopilot::engage(AutopilotAction::Orbit { well, plan: None }),
            ))
            .id();
        app.update();
        app.update();
        app.world_mut().entity_mut(ship).despawn();
        app.update();
        app.update();
        assert!(app
            .world()
            .resource::<NovaEventWorld>()
            .get_variable("ended")
            .is_none());
    }

    /// Lock lifecycle events fire once per edge. A target switch queues end-old
    /// before start-new, held locks stay quiet, and AI locks remain internal.
    #[test]
    fn player_lock_lifecycle_events_are_edge_triggered() {
        use nova_events::prelude::{EventHandler, GameEventsPlugin};
        use nova_gameplay::prelude::{GameObjectives, PlayerSpaceshipMarker, SpaceshipRootMarker};
        use nova_ship::prelude::{CombatLock, TravelLock};

        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<GameObjectives>();
        app.add_systems(Update, track_player_locks);

        fn count_handler(event: EventConfig, key: &str) -> EventHandler<NovaEventWorld> {
            let mut handler = EventHandler::<NovaEventWorld>::from(event);
            handler.add_action(EventActionConfig::VariableSet(VariableSetActionConfig {
                key: key.to_string(),
                expression: VariableExpressionNode::new_add(
                    VariableTermNode::new_factor(VariableFactorNode::new_name(key)),
                    VariableExpressionNode::new_term(VariableTermNode::new_factor(
                        VariableFactorNode::new_literal(VariableLiteral::Number(1.0)),
                    )),
                ),
            }));
            handler
        }
        for (event, key) in [
            (EventConfig::OnTravelLockStart, "travel_start"),
            (EventConfig::OnTravelLockEnd, "travel_end"),
            (EventConfig::OnCombatLockStart, "combat_start"),
            (EventConfig::OnCombatLockEnd, "combat_end"),
        ] {
            app.world_mut().spawn(count_handler(event, key));
            app.world_mut()
                .resource_mut::<NovaEventWorld>()
                .insert_variable(key.to_string(), VariableLiteral::Number(0.0));
        }
        for (event, edge) in [
            (EventConfig::OnTravelLockStart, "S"),
            (EventConfig::OnTravelLockEnd, "E"),
        ] {
            let mut handler = EventHandler::<NovaEventWorld>::from(event);
            handler.add_action(EventActionConfig::VariableSet(VariableSetActionConfig {
                key: "travel_order".to_string(),
                expression: VariableExpressionNode::new_add(
                    VariableTermNode::new_factor(VariableFactorNode::new_name("travel_order")),
                    VariableExpressionNode::new_term(VariableTermNode::new_factor(
                        VariableFactorNode::new_literal(VariableLiteral::String(edge.to_string())),
                    )),
                ),
            }));
            app.world_mut().spawn(handler);
        }
        app.world_mut()
            .resource_mut::<NovaEventWorld>()
            .insert_variable(
                "travel_order".to_string(),
                VariableLiteral::String(String::new()),
            );

        let count =
            |app: &App, key: &str| match app.world().resource::<NovaEventWorld>().get_variable(key)
            {
                Some(VariableLiteral::Number(value)) => *value,
                other => panic!("{key} count missing: {other:?}"),
            };
        let settle = |app: &mut App| {
            app.update();
            app.update();
        };

        let old_target = app.world_mut().spawn(EntityId::new("old_target")).id();
        let new_target = app.world_mut().spawn(EntityId::new("new_target")).id();
        let unnamed_target = app.world_mut().spawn_empty().id();
        let player = app
            .world_mut()
            .spawn((
                SpaceshipRootMarker,
                PlayerSpaceshipMarker,
                EntityId::new("player"),
                EntityTypeName::new(SPACESHIP_TYPE_NAME),
                TravelLock(None),
                CombatLock(None),
            ))
            .id();
        app.world_mut().spawn((
            SpaceshipRootMarker,
            EntityId::new("ai"),
            EntityTypeName::new(SPACESHIP_TYPE_NAME),
            TravelLock(None),
            CombatLock(Some(old_target)),
        ));
        settle(&mut app);

        app.world_mut().get_mut::<TravelLock>(player).unwrap().0 = Some(old_target);
        settle(&mut app);
        assert_eq!(count(&app, "travel_start"), 1.0);
        for _ in 0..20 {
            app.update();
        }
        assert_eq!(count(&app, "travel_start"), 1.0, "held lock stays quiet");

        app.world_mut().get_mut::<TravelLock>(player).unwrap().0 = Some(new_target);
        settle(&mut app);
        assert_eq!(count(&app, "travel_start"), 2.0);
        assert_eq!(count(&app, "travel_end"), 1.0);
        assert_eq!(
            app.world()
                .resource::<NovaEventWorld>()
                .get_variable("travel_order"),
            Some(&VariableLiteral::String("SES".to_string())),
            "target switch queues end-old before start-new"
        );

        app.world_mut().get_mut::<TravelLock>(player).unwrap().0 = None;
        app.world_mut().get_mut::<CombatLock>(player).unwrap().0 = Some(old_target);
        settle(&mut app);
        assert_eq!(count(&app, "travel_end"), 2.0);
        assert_eq!(count(&app, "combat_start"), 1.0);

        app.world_mut().get_mut::<CombatLock>(player).unwrap().0 = None;
        settle(&mut app);
        assert_eq!(count(&app, "combat_end"), 1.0);

        app.world_mut().get_mut::<TravelLock>(player).unwrap().0 = Some(unnamed_target);
        settle(&mut app);
        assert_eq!(
            count(&app, "travel_start"),
            2.0,
            "id-less targets stay quiet"
        );
        assert_eq!(count(&app, "combat_start"), 1.0, "AI locks never fire");
    }

    /// One counting handler per docking edge, each behind the `Entity` filter
    /// a waiting beat would use: the pair is named in the roles it DOCKED in,
    /// so both edges match the same two ids.
    fn docking_counters(app: &mut App) {
        use nova_events::prelude::EventHandler;

        for (event, key) in [
            (EventConfig::OnDocked, "docked"),
            (EventConfig::OnUndocked, "undocked"),
        ] {
            let mut handler = EventHandler::<NovaEventWorld>::from(event);
            handler.add_filter(EventFilterConfig::Entity(EntityFilterConfig {
                id: Some("derelict".to_string()),
                other_id: Some("tender".to_string()),
                ..default()
            }));
            handler.add_action(EventActionConfig::VariableSet(VariableSetActionConfig {
                key: key.to_string(),
                expression: VariableExpressionNode::new_add(
                    VariableTermNode::new_factor(VariableFactorNode::new_name(key)),
                    VariableExpressionNode::new_term(VariableTermNode::new_factor(
                        VariableFactorNode::new_literal(VariableLiteral::Number(1.0)),
                    )),
                ),
            }));
            app.world_mut().spawn(handler);
            app.world_mut()
                .resource_mut::<NovaEventWorld>()
                .insert_variable(key.to_string(), VariableLiteral::Number(0.0));
        }
    }

    fn docking_count(app: &App, key: &str) -> f64 {
        match app.world().resource::<NovaEventWorld>().get_variable(key) {
            Some(VariableLiteral::Number(value)) => *value,
            other => panic!("{key} count missing: {other:?}"),
        }
    }

    /// The names of the scenario events a rig fired, with their subject.
    #[derive(Resource, Default)]
    struct Heard(Vec<(&'static str, String)>);

    fn hear_events(app: &mut App) {
        app.init_resource::<Heard>();
        app.add_observer(|event: On<GameEvent>, mut heard: ResMut<Heard>| {
            let id = match event.info().field(ENTITY_ID_COMPONENT_NAME) {
                Some(GameEventField::Text(id)) => id.to_string(),
                _ => String::new(),
            };
            heard.0.push((event.name(), id));
        });
    }

    fn heard(app: &mut App) -> Vec<(&'static str, String)> {
        std::mem::take(&mut app.world_mut().resource_mut::<Heard>().0)
    }

    /// Taking the helm and handing it back report once each; a neutral dock,
    /// a station's own helm and a helm a Load restored report nothing.
    #[test]
    fn a_docked_pair_reports_the_helm_only_when_the_player_takes_or_returns_it() {
        use nova_ship::prelude::{DockedHelmType, DockingConnection};

        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.add_systems(Update, track_dock_helm);
        hear_events(&mut app);
        let hull = |app: &mut App, id: &str| {
            app.world_mut()
                .spawn((EntityId::new(id), EntityTypeName::new(SPACESHIP_TYPE_NAME)))
                .id()
        };
        let cadet = hull(&mut app, "cadet");
        let wreck = hull(&mut app, "wreck");
        let pair = |helm| DockingConnection {
            first_ship: cadet,
            first_section: Entity::PLACEHOLDER,
            second_ship: wreck,
            second_section: Entity::PLACEHOLDER,
            helm,
            measurement_fault: false,
        };

        let dock = app.world_mut().spawn(pair(DockedHelmType::Neutral)).id();
        app.update();
        assert!(heard(&mut app).is_empty(), "a neutral dock is no helm");
        app.world_mut()
            .entity_mut(dock)
            .insert(pair(DockedHelmType::Held(cadet)));
        app.update();
        app.update();
        assert_eq!(
            heard(&mut app),
            [(OnHelmTakenEvent::name(), "wreck".to_string())]
        );
        app.world_mut()
            .entity_mut(dock)
            .insert(pair(DockedHelmType::Neutral));
        app.update();
        assert_eq!(
            heard(&mut app),
            [(OnHelmReleasedEvent::name(), "wreck".to_string())]
        );

        app.world_mut().spawn(pair(DockedHelmType::Station(wreck)));
        app.update();
        assert!(heard(&mut app).is_empty(), "a station flies its own pair");

        let restored = app
            .world_mut()
            .spawn(pair(DockedHelmType::Held(cadet)))
            .id();
        echo_restored_dock(app.world_mut(), restored);
        app.update();
        assert!(heard(&mut app).is_empty(), "the save reported this helm");
    }

    /// The component lock reports each section it moves to, once, and a
    /// cleared one nothing.
    #[test]
    fn the_component_lock_reports_each_section_it_moves_to() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.add_systems(Update, track_component_lock);
        hear_events(&mut app);
        let target = app.world_mut().spawn(EntityId::new("raider")).id();
        let drive = app.world_mut().spawn(EntityId::new("drive")).id();
        let gun = app.world_mut().spawn(EntityId::new("gun")).id();
        let ship = app
            .world_mut()
            .spawn((
                SpaceshipRootMarker,
                PlayerSpaceshipMarker,
                EntityId::new("cadet"),
                EntityTypeName::new(SPACESHIP_TYPE_NAME),
                CombatLock(Some(target)),
                ComponentLock::default(),
            ))
            .id();
        let step = |app: &mut App, section| {
            app.world_mut()
                .get_mut::<ComponentLock>(ship)
                .unwrap()
                .section = section;
            app.update();
            app.update();
            heard(app).len()
        };
        let moves = [None, Some(drive), Some(gun), None, Some(gun)];
        assert_eq!(
            moves.map(|section| step(&mut app, section)),
            [0, 1, 1, 0, 1]
        );
    }

    /// The lifecycle reads off the connection entity alone: one capture, one
    /// release, a held dock that stays quiet, and silence for hulls no
    /// scenario named.
    #[test]
    fn a_docking_connection_reports_one_capture_and_one_release() {
        use nova_events::prelude::GameEventsPlugin;
        use nova_gameplay::prelude::GameObjectives;
        use nova_ship::prelude::{DockedHelmType, DockingConnection};

        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<GameObjectives>();
        app.add_systems(Update, track_docking_transitions);
        docking_counters(&mut app);

        let settle = |app: &mut App| {
            app.update();
            app.update();
        };
        let hull = |app: &mut App, id: &str| {
            app.world_mut()
                .spawn((EntityId::new(id), EntityTypeName::new(SPACESHIP_TYPE_NAME)))
                .id()
        };
        let tender = hull(&mut app, "tender");
        let derelict = hull(&mut app, "derelict");
        let pair = |first_ship, second_ship| DockingConnection {
            first_ship,
            first_section: Entity::PLACEHOLDER,
            second_ship,
            second_section: Entity::PLACEHOLDER,
            helm: DockedHelmType::Neutral,
            measurement_fault: false,
        };

        let connection = app.world_mut().spawn(pair(tender, derelict)).id();
        settle(&mut app);
        assert_eq!(docking_count(&app, "docked"), 1.0);
        assert_eq!(docking_count(&app, "undocked"), 0.0);
        for _ in 0..10 {
            app.update();
        }
        assert_eq!(
            docking_count(&app, "docked"),
            1.0,
            "a held dock stays quiet"
        );

        app.world_mut().entity_mut(connection).despawn();
        settle(&mut app);
        assert_eq!(docking_count(&app, "undocked"), 1.0);
        assert_eq!(docking_count(&app, "docked"), 1.0);
        for _ in 0..10 {
            app.update();
        }
        assert_eq!(
            docking_count(&app, "undocked"),
            1.0,
            "a released dock reports once"
        );

        // A hull destroyed while docked takes its own echo with it; the
        // survivor still names the pair, once, in the roles it docked in.
        let connection = app.world_mut().spawn(pair(tender, derelict)).id();
        settle(&mut app);
        assert_eq!(docking_count(&app, "docked"), 2.0);
        app.world_mut().entity_mut(tender).despawn();
        app.world_mut().entity_mut(connection).despawn();
        settle(&mut app);
        assert_eq!(
            docking_count(&app, "undocked"),
            2.0,
            "the surviving hull reports the release exactly once"
        );

        let (first, second) = (
            app.world_mut().spawn_empty().id(),
            app.world_mut().spawn_empty().id(),
        );
        app.world_mut().spawn(pair(first, second));
        settle(&mut app);
        assert_eq!(
            docking_count(&app, "docked"),
            2.0,
            "hulls no scenario named stay quiet"
        );
    }

    /// A dock a Load rebuilds is not a new capture: its echo is written with
    /// it, so the tracker reports no `OnDocked`, and still reports its
    /// release once.
    #[test]
    fn a_restored_dock_reports_no_capture_and_one_release() {
        use nova_events::prelude::GameEventsPlugin;
        use nova_gameplay::prelude::GameObjectives;
        use nova_ship::prelude::{DockedHelmType, DockingConnection};

        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<GameObjectives>();
        app.add_systems(Update, track_docking_transitions);
        docking_counters(&mut app);

        let hull = |app: &mut App, id: &str| {
            app.world_mut()
                .spawn((EntityId::new(id), EntityTypeName::new(SPACESHIP_TYPE_NAME)))
                .id()
        };
        let tender = hull(&mut app, "tender");
        let derelict = hull(&mut app, "derelict");
        let connection = app
            .world_mut()
            .spawn(DockingConnection {
                first_ship: tender,
                first_section: Entity::PLACEHOLDER,
                second_ship: derelict,
                second_section: Entity::PLACEHOLDER,
                helm: DockedHelmType::Held(tender),
                measurement_fault: false,
            })
            .id();
        echo_restored_dock(app.world_mut(), connection);
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(
            docking_count(&app, "docked"),
            0.0,
            "a restored dock is no capture"
        );

        app.world_mut().entity_mut(connection).despawn();
        app.update();
        app.update();
        assert_eq!(docking_count(&app, "undocked"), 1.0);
    }

    /// The whole chain on two real hulls: `DOCK` builds the joint, the tracker
    /// names the pair in the authored vocabulary, and a release asked for by
    /// the OTHER hull still reports the pair in the roles it docked in.
    ///
    /// Real avian, for the reason the port's own tests use it: the thing a
    /// dock produces is a joint between two rigid bodies, and the release
    /// paths this event has to cover are physics-driven.
    #[test]
    fn a_flown_dock_and_release_reach_the_scenario_handlers() {
        use avian3d::prelude::{Collider, ColliderDensity, RigidBody};
        use nova_events::prelude::GameEventsPlugin;
        use nova_gameplay::{
            prelude::{GameObjectives, SpaceshipRootMarker},
            test_support::{settle, unfinished_integrity_physics_app},
        };
        use nova_ship::prelude::{
            docking_section, DockingConnectionRequest, DockingReleaseRequest, DockingSectionConfig,
            DockingSectionPlugin, DockingSystems,
        };

        let mut app = unfinished_integrity_physics_app();
        app.add_plugins(DockingSectionPlugin { render: false });
        app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
        app.init_resource::<GameObjectives>();
        // The production ordering: after the release pass, so a connection
        // taken away this tick is already gone when the echo is compared.
        app.add_systems(
            FixedUpdate,
            track_docking_transitions.after(DockingSystems::Release),
        );
        app.finish();
        docking_counters(&mut app);

        // Two one-cell hulls nose to nose down Z with a port each on the
        // facing end, half a cell apart - well inside the shipped 10 m
        // capture distance.
        let hull = |app: &mut App, id: &str, at: Vec3, rotation: Quat| {
            let ship = app
                .world_mut()
                .spawn((
                    SpaceshipRootMarker,
                    EntityId::new(id),
                    EntityTypeName::new(SPACESHIP_TYPE_NAME),
                    RigidBody::Dynamic,
                    Transform::from_translation(at).with_rotation(rotation),
                ))
                .id();
            app.world_mut().spawn((
                ChildOf(ship),
                Transform::default(),
                Collider::cuboid(1.0, 1.0, 1.0),
                ColliderDensity(1.0),
            ));
            app.world_mut().spawn((
                ChildOf(ship),
                Transform::default(),
                docking_section(DockingSectionConfig::default()),
            ));
            ship
        };
        let tender = hull(&mut app, "tender", Vec3::ZERO, Quat::IDENTITY);
        let derelict = hull(
            &mut app,
            "derelict",
            Vec3::NEG_Z * 1.5,
            Quat::from_rotation_y(std::f32::consts::PI),
        );
        settle(&mut app);

        app.world_mut().trigger(DockingConnectionRequest {
            entity: tender,
            target: derelict,
        });
        settle(&mut app);
        assert_eq!(
            docking_count(&app, "docked"),
            1.0,
            "the capture names the asking hull as the other party"
        );
        assert_eq!(docking_count(&app, "undocked"), 0.0);

        app.world_mut()
            .trigger(DockingReleaseRequest { entity: derelict });
        settle(&mut app);
        assert_eq!(
            docking_count(&app, "undocked"),
            1.0,
            "either hull may let go, and the pair keeps its docked roles"
        );
        assert_eq!(docking_count(&app, "docked"), 1.0);
    }

    /// A counting handler: `key += 1` on every `event`.
    fn edge_counter(app: &mut App, event: EventConfig, key: &str) {
        use nova_events::prelude::EventHandler;

        let mut handler = EventHandler::<NovaEventWorld>::from(event);
        handler.add_action(EventActionConfig::VariableSet(VariableSetActionConfig {
            key: key.to_string(),
            expression: VariableExpressionNode::new_add(
                VariableTermNode::new_factor(VariableFactorNode::new_name(key)),
                VariableExpressionNode::new_term(VariableTermNode::new_factor(
                    VariableFactorNode::new_literal(VariableLiteral::Number(1.0)),
                )),
            ),
        }));
        app.world_mut().spawn(handler);
        app.world_mut()
            .resource_mut::<NovaEventWorld>()
            .insert_variable(key.to_string(), VariableLiteral::Number(0.0));
    }

    fn edge_count(app: &App, key: &str) -> f64 {
        match app.world().resource::<NovaEventWorld>().get_variable(key) {
            Some(VariableLiteral::Number(value)) => *value,
            other => panic!("{key} count missing: {other:?}"),
        }
    }

    /// A second ship docks at a station while the first one's joint is already
    /// marked: `order_docking_joints` panics when the two sit in two tables.
    #[test]
    fn a_reported_helm_keeps_the_docking_joint_in_its_table() {
        let mut world = World::new();
        let joint = world.spawn(EntityId::new("joint")).id();
        let table = |world: &World| world.entity(joint).location().table_id;
        let before = table(&world);
        world.entity_mut(joint).insert(HelmEcho(None));
        assert_eq!(table(&world), before);
    }

    /// A Load puts the player's locks back on a fresh ship root. Both locks
    /// were reported before the save, so the Load fires no lock start, and
    /// a release after it fires the one end.
    #[test]
    fn a_restored_lock_reports_no_start_and_one_end() {
        use nova_events::prelude::GameEventsPlugin;
        use nova_gameplay::prelude::{GameObjectives, PlayerSpaceshipMarker, SpaceshipRootMarker};
        use nova_ship::prelude::{CombatLock, TravelLock};

        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<GameObjectives>();
        app.add_systems(Update, (track_player_locks, track_component_lock));
        for (event, key) in [
            (EventConfig::OnTravelLockStart, "travel_start"),
            (EventConfig::OnTravelLockEnd, "travel_end"),
            (EventConfig::OnCombatLockStart, "combat_start"),
            (EventConfig::OnCombatLockEnd, "combat_end"),
            (EventConfig::OnComponentLock, "component"),
        ] {
            edge_counter(&mut app, event, key);
        }

        // The Load's controls restore: the locks land on the thawed ship
        // with the target the save named.
        let target = app.world_mut().spawn(EntityId::new("target")).id();
        let section = app.world_mut().spawn(EntityId::new("section")).id();
        let player = app
            .world_mut()
            .spawn((
                SpaceshipRootMarker,
                PlayerSpaceshipMarker,
                EntityId::new("player"),
                EntityTypeName::new(SPACESHIP_TYPE_NAME),
                TravelLock(Some(target)),
                CombatLock(Some(target)),
                ComponentLock {
                    section: Some(section),
                    ..default()
                },
            ))
            .id();
        echo_restored_locks(app.world_mut(), player);
        for _ in 0..6 {
            app.update();
        }
        assert_eq!(
            edge_count(&app, "travel_start"),
            0.0,
            "a restored travel lock fires no start"
        );
        assert_eq!(
            edge_count(&app, "combat_start"),
            0.0,
            "a restored combat lock fires no start"
        );
        assert_eq!(
            edge_count(&app, "component"),
            0.0,
            "a restored component lock reports nothing"
        );

        app.world_mut().get_mut::<TravelLock>(player).unwrap().0 = None;
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(
            edge_count(&app, "travel_end"),
            1.0,
            "its release fires one end"
        );
        assert_eq!(edge_count(&app, "combat_end"), 0.0);
    }

    /// A ship saved three quarters round its ring loads still on it: the
    /// Load fires no second `OnOrbitStart` and keeps the lap progress, so
    /// the last quarter closes the lap. The well and the ship are new
    /// entities after the Load, as a thaw makes them.
    #[test]
    fn a_ship_saved_mid_lap_loads_on_its_ring_with_its_lap_progress() {
        use nova_gameplay::prelude::SpaceshipRootMarker;
        use nova_ship::prelude::{Autopilot, AutopilotAction, AutopilotPhase};

        let mut rig = LapRig::new();
        edge_counter(&mut rig.app, EventConfig::OnOrbitStart, "starts");
        rig.fly(AutopilotPhase::Hold, 270);
        assert_eq!(rig.laps(), 0.0, "three quarters of the ring is not a lap");

        // The Load: the well and the ship despawn and come back as new
        // entities in the same pose, the ship still on its ring.
        let world = rig.app.world_mut();
        let saved = freeze_orbit_echo(world, rig.ship).expect("the ship reports its orbit");
        let mut autopilot = *world.get::<Autopilot>(rig.ship).unwrap();
        let pose = *world.get::<GlobalTransform>(rig.ship).unwrap();
        let AutopilotAction::Orbit { well, plan } = autopilot.action else {
            panic!("the rig ship orbits");
        };
        world.entity_mut(rig.ship).despawn();
        world.entity_mut(well).despawn();
        let well = world
            .spawn((
                EntityId::new("well"),
                GlobalTransform::from_translation(Vec3::ZERO),
            ))
            .id();
        autopilot.action = AutopilotAction::Orbit { well, plan };
        autopilot.phase = AutopilotPhase::Hold;
        let mut commands = world.commands();
        let mut ship = commands.spawn((
            SpaceshipRootMarker,
            EntityId::new("ship"),
            EntityTypeName::new(SPACESHIP_TYPE_NAME),
            pose,
            autopilot,
        ));
        thaw_orbit_echo(&mut ship, saved.clone());
        rig.ship = ship.id();
        world.flush();
        assert_eq!(
            freeze_orbit_echo(world, rig.ship),
            Some(saved),
            "a second save equals the first"
        );

        rig.fly(AutopilotPhase::Hold, TICKS_TO_CLOSE_A_LAP - 270);
        assert_eq!(rig.laps(), 1.0, "the Load kept the lap progress");
        // The rig's first frame fired the one start, before the counter.
        assert_eq!(
            edge_count(&rig.app, "starts"),
            0.0,
            "the Load fires no second OnOrbitStart"
        );
    }
}
