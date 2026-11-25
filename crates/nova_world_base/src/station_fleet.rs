//! Station fleets, live: the runs a living station's workers fly while their
//! cell is in the window.
//!
//! [`drive_worker_runs`] is the one system that gives a worker's run its
//! helm orders. Every frame it walks each settled, intact AI worker whose
//! [`StationAssignment`] is a [`WorkerRunType::Mine`] run, and reads where it
//! stands on the run from the ship itself:
//!
//! - docked at its station with ore aboard, it unloads every stack the
//!   station's hold has room for, and triggers [`StationDelivered`] per item.
//!   A station with no room keeps the worker docked until it has room;
//! - docked with an empty hold, it stays [`WORKER_DWELL`] of play, then
//!   cancels its Dock order and asks to be let go;
//! - undocked, with its hold full (room for less than one unit of its site's
//!   ore), with cargo aboard and no site to go back to, or under fire
//!   ([`AIThreat::under_fire`]), it takes a Dock order home;
//! - undocked otherwise, it takes a Mine order at its site. A Mine order
//!   whose hold fills is cancelled for the Dock order home.
//!
//! A worker never takes the station's kept port: an AI Dock order never
//! does. A failed Dock or Mine order is retried after [`WORKER_RETRY`] of
//! play. A script order on a worker is left alone until it is gone.
//!
//! Nothing of a run is saved but the assignment and the hold. A thawed or
//! loaded worker carries no helm order, so the next frame derives its leg
//! again: a full hold flies home, an empty one flies to its site, and a
//! restored dock unloads or departs. A frozen worker flies nothing: no run is
//! simulated off the window.
//!
//! A site the window holds no rock for while its station is live is gone
//! (cut out, or destroyed): the worker brings home what it carries, then its
//! run turns [`WorkerRunType::Idle`] with a warning. A station that stops
//! living, or is destroyed ([`unassign_workers_on_loss`]), loses its
//! workers: each drops its assignment with a warning and stays in the world
//! as an ordinary generated ship. An Idle worker behaves like any other
//! generated ship, station visits included.

use std::collections::HashMap;

use bevy::prelude::*;
use nova_events::prelude::{EventKind, GameEvent, GeneratedBodyId, OnDestroyedEvent};
use nova_gameplay::prelude::{
    DerelictShipMarker, GameItems, NeutralizedMarker, OwnedShipMarker, OwnedStationMarker,
    PlayerFleetMarker, PlayerSpaceshipMarker, ShipInventory, SpaceshipRootMarker,
    StationAssignment, StationDelivered, StationMarker, WorkerRunType, WorldClock,
};
use nova_scenario::prelude::{ore_for_asteroid_kind, AsteroidKind, AsteroidMarker};
use nova_ship::prelude::{
    cancel_ship_order, AISpaceshipMarker, AIThreat, DockedShip, DockingConnection,
    DockingReleaseRequest, ShipHelmOrder, ShipOrderDirective, ShipOrderHelmAuthority,
    ShipOrderReported, ShipOrderReports,
};
use nova_world::prelude::WorldConfig;

use crate::{jobs::event_subject, NovaLayeredWorld};

/// The play seconds an unloaded worker stays docked before it leaves.
pub const WORKER_DWELL: f64 = 10.0;

/// The play seconds a worker waits after a failed Dock or Mine order before
/// it takes the order again.
pub const WORKER_RETRY: f64 = 30.0;

/// The helm order key a worker's Mine order is reported under.
fn mine_key(worker: &GeneratedBodyId) -> String {
    format!("{worker}_mine")
}

/// The helm order key a worker's Dock order home is reported under.
fn home_key(worker: &GeneratedBodyId) -> String {
    format!("{worker}_home")
}

/// What the driver remembers of one live worker between frames. Not saved:
/// a thawed or loaded worker starts with none and derives its leg again.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct WorkerMemory {
    /// When the worker stood docked at home with an empty hold, in play
    /// seconds: its dwell counts from here.
    emptied_at: Option<f64>,
    /// It asked to be let go and has not undocked yet.
    leaving: bool,
    /// A failed order is not taken again before this, in play seconds.
    retry_at: Option<f64>,
    /// The station's full hold is already logged for this stay.
    logged_full: bool,
}

/// One live station a worker may work for.
struct LiveStation {
    entity: Entity,
    /// Carries its hold: a thawed station gets it when it settles.
    settled: bool,
    /// Intact, not derelict and not the player's.
    living: bool,
}

/// Fly every live miner's run. See the module docs for the rules.
#[expect(
    clippy::too_many_arguments,
    reason = "one system owning every worker's run, both holds and the memory"
)]
#[expect(
    clippy::type_complexity,
    reason = "the worker and station queries each read their markers"
)]
pub(crate) fn drive_worker_runs(
    mut commands: Commands,
    clock: Res<WorldClock>,
    items: Res<GameItems>,
    mut workers: Query<
        (
            (
                Entity,
                &GeneratedBodyId,
                &mut StationAssignment,
                Has<ShipInventory>,
                Option<&AIThreat>,
            ),
            (
                Option<&ShipHelmOrder>,
                Has<ShipOrderReported>,
                Has<ShipOrderHelmAuthority>,
                Option<&DockedShip>,
                Has<ShipOrderReports>,
            ),
            (
                Has<AISpaceshipMarker>,
                Has<NeutralizedMarker>,
                Has<DerelictShipMarker>,
                Has<PlayerSpaceshipMarker>,
                Has<PlayerFleetMarker>,
                Has<OwnedShipMarker>,
            ),
        ),
        (With<SpaceshipRootMarker>, Without<StationMarker>),
    >,
    stations: Query<
        (
            Entity,
            &GeneratedBodyId,
            Has<ShipInventory>,
            (
                Has<DerelictShipMarker>,
                Has<NeutralizedMarker>,
                Has<OwnedStationMarker>,
            ),
        ),
        With<StationMarker>,
    >,
    rocks: Query<(Entity, &GeneratedBodyId, &AsteroidKind), With<AsteroidMarker>>,
    connections: Query<&DockingConnection>,
    mut holds: Query<&mut ShipInventory>,
    mut memory: Local<HashMap<Entity, WorkerMemory>>,
) {
    let now = clock.play_seconds;
    let live_stations: HashMap<&GeneratedBodyId, LiveStation> = stations
        .iter()
        .map(|(entity, id, settled, (derelict, neutralized, owned))| {
            (
                id,
                LiveStation {
                    entity,
                    settled,
                    living: !(derelict || neutralized || owned),
                },
            )
        })
        .collect();
    let live_rocks: HashMap<&GeneratedBodyId, (Entity, &AsteroidKind)> = rocks
        .iter()
        .map(|(entity, id, kind)| (id, (entity, kind)))
        .collect();
    memory.retain(|worker, _| workers.contains(*worker));

    for (
        (worker, id, mut assignment, settled, threat),
        (order, reported, authority, docked, has_reports),
        (ai, neutralized, derelict, player, fleet, owned),
    ) in &mut workers
    {
        if !ai || neutralized || derelict || player || fleet || owned || !settled {
            continue;
        }
        let WorkerRunType::Mine { site } = &assignment.run else {
            continue;
        };
        // A station out of the window is frozen with its worker, or the
        // worker drifted out of its cell: either way nothing flies.
        let Some(station) = live_stations.get(&assignment.station) else {
            continue;
        };
        if !station.settled {
            continue;
        }
        let (mine, home) = (mine_key(id), home_key(id));
        let ours = order.is_some_and(|order| order.key == mine || order.key == home);
        let flying_home = order.is_some_and(|order| order.key == home);
        if !station.living {
            warn!(
                "nova_world_base: worker '{id}' drops its assignment: '{}' is no longer a living \
                 station",
                assignment.station
            );
            commands.entity(worker).remove::<StationAssignment>();
            if ours {
                commands.queue(move |world: &mut World| cancel_ship_order(world, worker));
            }
            continue;
        }
        if order.is_some() && !ours {
            // A script ordered the worker elsewhere: the run gives way.
            continue;
        }
        let state = memory.entry(worker).or_default();
        // A rock of a kind that yields no ore is no site: the planner never
        // picks one, and the run treats it as gone.
        let site_rock = live_rocks
            .get(site)
            .and_then(|&(rock, kind)| ore_for_asteroid_kind(&kind.0).map(|ore| (rock, ore)));
        let docked_home = docked.is_some_and(|docked| {
            connections
                .get(docked.connection)
                .is_ok_and(|connection| connection.joins(station.entity))
        });
        let install = |commands: &mut Commands, key: String, directive: ShipOrderDirective| {
            if !has_reports {
                commands.entity(worker).insert(ShipOrderReports::default());
            }
            commands
                .entity(worker)
                .insert((ShipHelmOrder::new(key, directive), ShipOrderHelmAuthority));
        };

        if docked_home {
            if state.leaving {
                continue;
            }
            let carrying = holds.get(worker).is_ok_and(|hold| !hold.is_empty());
            if carrying {
                let moved = unload(&mut commands, &items, &mut holds, worker, station.entity);
                let still = holds.get(worker).is_ok_and(|hold| !hold.is_empty());
                if moved > 0 {
                    info!(
                        "nova_world_base: worker '{id}' unloads {moved} item(s) into '{}' at \
                         {now:.1} s of play",
                        assignment.station
                    );
                }
                if still {
                    if !state.logged_full {
                        info!(
                            "nova_world_base: worker '{id}' waits docked: '{}' has no room for \
                             its hold",
                            assignment.station
                        );
                        state.logged_full = true;
                    }
                } else {
                    state.emptied_at = Some(now);
                }
            } else if state.emptied_at.is_none() {
                state.emptied_at = Some(now);
            }
            if order.is_none() {
                // A restored dock after a thaw or a Load: the order holds it
                // so the worker's own AI never flies the docked hull.
                install(
                    &mut commands,
                    home,
                    ShipOrderDirective::Dock {
                        station: station.entity,
                    },
                );
            } else if state
                .emptied_at
                .is_some_and(|emptied| now - emptied >= WORKER_DWELL)
            {
                info!(
                    "nova_world_base: worker '{id}' leaves '{}' at {now:.1} s of play",
                    assignment.station
                );
                *state = WorkerMemory {
                    leaving: true,
                    ..WorkerMemory::default()
                };
                commands.queue(move |world: &mut World| {
                    cancel_ship_order(world, worker);
                    world.trigger(DockingReleaseRequest { entity: worker });
                });
            }
            continue;
        }
        if docked.is_some() {
            // Docked somewhere else: never by a run's own order.
            continue;
        }
        state.leaving = false;

        let Ok(hold) = holds.get(worker) else {
            continue;
        };
        let carrying = !hold.is_empty();
        let free_g = hold.free_g(&items);
        let full = site_rock.map_or(free_g == 0, |(_, ore)| free_g < items.role(ore).mass_g);
        let under_fire = threat.is_some_and(AIThreat::under_fire);
        let go_home = full || under_fire || (carrying && site_rock.is_none());

        if ours && reported && !authority {
            // The order failed: wait, then take the leg again.
            warn!(
                "nova_world_base: worker '{id}' order '{}' failed; retrying in {WORKER_RETRY:.0} \
                 s of play",
                order.map_or("", |order| order.key.as_str())
            );
            state.retry_at = Some(now + WORKER_RETRY);
            commands.queue(move |world: &mut World| cancel_ship_order(world, worker));
            continue;
        }
        if ours {
            if go_home && !flying_home {
                if under_fire {
                    info!("nova_world_base: worker '{id}' is under fire and runs home");
                }
                commands.queue(move |world: &mut World| cancel_ship_order(world, worker));
            }
            continue;
        }
        if state.retry_at.is_some_and(|retry| now < retry) {
            continue;
        }
        state.retry_at = None;
        if go_home {
            install(
                &mut commands,
                home,
                ShipOrderDirective::Dock {
                    station: station.entity,
                },
            );
            continue;
        }
        match site_rock {
            Some((rock, _)) => {
                install(&mut commands, mine, ShipOrderDirective::Mine { rock });
            }
            None => {
                warn!(
                    "nova_world_base: worker '{id}' stops mining: its site '{site}' is gone; its \
                     run turns Idle"
                );
                assignment.run = WorkerRunType::Idle;
            }
        }
    }
}

/// Move every stack of `worker`'s hold that `station`'s hold has room for,
/// and trigger [`StationDelivered`] per item moved. Returns how many items
/// moved.
///
/// # Panics
///
/// When either root has no hold: a settled worker and a settled station
/// carry one.
fn unload(
    commands: &mut Commands,
    items: &GameItems,
    holds: &mut Query<&mut ShipInventory>,
    worker: Entity,
    station: Entity,
) -> u32 {
    let Ok([mut from, mut into]) = holds.get_many_mut([worker, station]) else {
        panic!("unload: worker {worker:?} or station {station:?} has no hold");
    };
    let stacks: Vec<_> = from
        .stacks()
        .map(|(item, count)| (item.clone(), count))
        .collect();
    let mut moved = 0;
    for (item, count) in stacks {
        let room = into.free_g(items) / items.design(&item).mass_g.max(1);
        let count = count.min(room);
        if count == 0 {
            continue;
        }
        from.remove(&item, count);
        into.add(items, &item, count);
        moved += count;
        commands.trigger(StationDelivered {
            station,
            worker,
            item,
            count,
        });
    }
    moved
}

/// Drop the assignment of every live worker of a station on the station's
/// `ondestroyed`: the worker stays in the world as an ordinary generated
/// ship. A neutralized station stays, and the driver unassigns its workers
/// by its marker.
pub(crate) fn unassign_workers_on_loss(
    event: On<GameEvent>,
    mut commands: Commands,
    config: Option<Res<WorldConfig<NovaLayeredWorld>>>,
    workers: Query<(
        Entity,
        &GeneratedBodyId,
        &StationAssignment,
        Option<&ShipHelmOrder>,
    )>,
) {
    // Without a world no worker was ever assigned.
    if config.is_none() || event.name() != OnDestroyedEvent::name() {
        return;
    }
    let Some(subject) = event_subject(&event) else {
        return;
    };
    for (worker, id, assignment, order) in &workers {
        if assignment.station.to_string() != subject {
            continue;
        }
        warn!(
            "nova_world_base: worker '{id}' drops its assignment: '{}' was destroyed",
            assignment.station
        );
        commands.entity(worker).remove::<StationAssignment>();
        let (mine, home) = (mine_key(id), home_key(id));
        if order.is_some_and(|order| order.key == mine || order.key == home) {
            commands.queue(move |world: &mut World| cancel_ship_order(world, worker));
        }
    }
}

#[cfg(test)]
mod tests {
    use nova_events::prelude::SectorCoord;
    use nova_gameplay::prelude::{ItemDesignId, ItemRoleType};
    use nova_scenario::prelude::KIND_ROCK;
    use nova_ship::prelude::{DockedHelmType, DockingSectionMarker};

    use super::*;

    /// A miner, its station and its site rock, in an app that runs only the
    /// run driver. The test plays the flight: it fills the hold as a held
    /// beam would, reports orders done, and docks and undocks the miner by
    /// hand, as the order layer and the docking plugin would.
    struct Rig {
        app: App,
        miner: Entity,
        station: Entity,
        rock: Entity,
        miner_id: GeneratedBodyId,
        items: GameItems,
    }

    /// The units of stone ore a miner's hold takes.
    const HOLD_UNITS: u32 = 4;

    #[derive(Resource, Default)]
    struct Delivered(Vec<StationDelivered>);

    fn ore() -> ItemDesignId {
        ItemDesignId::from(ItemRoleType::StoneOre)
    }

    impl Rig {
        fn new() -> Self {
            let items = nova_gameplay::test_support::test_items();
            let coord = SectorCoord::new(0, 0, 0);
            let miner_id = GeneratedBodyId::new(coord, "miner", 0);
            let station_id = GeneratedBodyId::new(coord, "station", 0);
            let rock_id = GeneratedBodyId::new(coord, "rock", 0);
            let mut app = App::new();
            app.insert_resource(WorldClock::default())
                .insert_resource(items.clone())
                .init_resource::<Delivered>()
                .add_systems(Update, drive_worker_runs)
                .add_observer(|event: On<StationDelivered>, mut log: ResMut<Delivered>| {
                    log.0.push(event.event().clone());
                });
            let station = app
                .world_mut()
                .spawn((
                    SpaceshipRootMarker,
                    StationMarker,
                    station_id.clone(),
                    ShipInventory::new(&items, 1_000_000, []),
                ))
                .id();
            app.world_mut()
                .spawn((DockingSectionMarker, ChildOf(station)));
            let rock = app
                .world_mut()
                .spawn((
                    AsteroidMarker,
                    rock_id.clone(),
                    AsteroidKind(KIND_ROCK.into()),
                ))
                .id();
            let hold = ShipInventory::new(&items, items.design(&ore()).mass_g * HOLD_UNITS, []);
            let mut rig = Self {
                app,
                miner: Entity::PLACEHOLDER,
                station,
                rock,
                miner_id,
                items,
            };
            rig.miner = rig.spawn_miner(
                StationAssignment {
                    station: station_id,
                    run: WorkerRunType::Mine { site: rock_id },
                },
                hold,
            );
            rig
        }

        fn spawn_miner(&mut self, assignment: StationAssignment, hold: ShipInventory) -> Entity {
            self.app
                .world_mut()
                .spawn((
                    SpaceshipRootMarker,
                    AISpaceshipMarker,
                    self.miner_id.clone(),
                    assignment,
                    hold,
                ))
                .id()
        }

        fn at(&mut self, play_seconds: f64) {
            self.app
                .world_mut()
                .resource_mut::<WorldClock>()
                .play_seconds = play_seconds;
            self.app.update();
        }

        fn order(&self) -> Option<(String, ShipOrderDirective)> {
            self.app
                .world()
                .get::<ShipHelmOrder>(self.miner)
                .map(|order| (order.key.clone(), order.directive.clone()))
        }

        fn mine_order(&self) -> Option<(String, ShipOrderDirective)> {
            Some((
                mine_key(&self.miner_id),
                ShipOrderDirective::Mine { rock: self.rock },
            ))
        }

        fn home_order(&self) -> Option<(String, ShipOrderDirective)> {
            Some((
                home_key(&self.miner_id),
                ShipOrderDirective::Dock {
                    station: self.station,
                },
            ))
        }

        fn held(&self, root: Entity) -> u32 {
            self.app
                .world()
                .get::<ShipInventory>(root)
                .unwrap()
                .count(&ore())
        }

        /// Cut `count` units into the miner's hold, as its held beam would.
        fn cut(&mut self, count: u32) {
            let items = self.items.clone();
            self.app
                .world_mut()
                .get_mut::<ShipInventory>(self.miner)
                .unwrap()
                .add(&items, &ore(), count);
        }

        /// The order layer reports the miner's order done; a hold keeps it.
        fn report(&mut self) {
            self.app
                .world_mut()
                .entity_mut(self.miner)
                .insert(ShipOrderReported);
        }

        /// Join the miner and the station in a connection, as a capture does.
        fn capture(&mut self) {
            let port = self
                .app
                .world_mut()
                .query_filtered::<Entity, With<DockingSectionMarker>>()
                .iter(self.app.world())
                .next()
                .unwrap();
            let connection = self
                .app
                .world_mut()
                .spawn(DockingConnection {
                    first_ship: self.miner,
                    first_section: port,
                    second_ship: self.station,
                    second_section: port,
                    helm: DockedHelmType::Station(self.station),
                    measurement_fault: false,
                })
                .id();
            self.app
                .world_mut()
                .entity_mut(self.miner)
                .insert(DockedShip {
                    connection,
                    helm: Quat::IDENTITY,
                    drives: false,
                });
        }

        /// The undock a release asks for.
        fn undock(&mut self) {
            let connection = self
                .app
                .world()
                .get::<DockedShip>(self.miner)
                .unwrap()
                .connection;
            self.app.world_mut().despawn(connection);
            self.app
                .world_mut()
                .entity_mut(self.miner)
                .remove::<DockedShip>();
        }
    }

    /// One full run: the miner takes a Mine order at its site, a full hold
    /// trades it for a Dock order home, the capture unloads every unit into
    /// the station's hold with one delivery, and the dwell lets it go back to
    /// its site with an empty hold.
    #[test]
    fn a_miner_cuts_a_full_hold_flies_home_and_its_station_hold_rises() {
        let mut rig = Rig::new();
        rig.at(0.0);
        assert_eq!(
            rig.order(),
            rig.mine_order(),
            "an empty miner flies to its site"
        );

        // The beam is on the rock and cutting; the hold is not full yet.
        rig.report();
        rig.cut(HOLD_UNITS - 1);
        rig.at(1.0);
        assert_eq!(
            rig.order(),
            rig.mine_order(),
            "a hold with room keeps cutting"
        );

        rig.cut(1);
        rig.at(2.0);
        assert_eq!(rig.order(), None, "a full hold cancels the Mine order");
        rig.at(3.0);
        assert_eq!(rig.order(), rig.home_order(), "a full hold flies home");

        rig.capture();
        rig.report();
        assert_eq!(rig.held(rig.station), 0);
        rig.at(4.0);
        assert_eq!(
            rig.held(rig.station),
            HOLD_UNITS,
            "the station hold takes the miner's ore"
        );
        assert_eq!(rig.held(rig.miner), 0, "the miner's hold is empty");
        let delivered = &rig.app.world().resource::<Delivered>().0;
        assert_eq!(
            delivered,
            &[StationDelivered {
                station: rig.station,
                worker: rig.miner,
                item: ore(),
                count: HOLD_UNITS,
            }]
        );

        rig.at(4.0 + WORKER_DWELL - 1.0);
        assert_eq!(rig.order(), rig.home_order(), "the miner dwells docked");
        rig.at(4.0 + WORKER_DWELL);
        assert_eq!(rig.order(), None, "the dwell over, the miner lets go");
        rig.undock();
        rig.at(5.0 + WORKER_DWELL);
        assert_eq!(rig.order(), rig.mine_order(), "an empty miner goes back");
        assert_eq!(
            rig.app.world().resource::<Delivered>().0.len(),
            1,
            "nothing delivers twice"
        );
    }

    /// A thaw or a Load brings a miner back with its hold and no order: a
    /// full hold flies home. A site that is gone sends the cargo home, and
    /// the empty miner's run turns Idle and takes no order.
    #[test]
    fn a_thawed_full_miner_flies_home_and_a_lost_site_turns_its_run_idle() {
        let mut rig = Rig::new();
        rig.cut(HOLD_UNITS);
        let assignment = rig
            .app
            .world()
            .get::<StationAssignment>(rig.miner)
            .unwrap()
            .clone();
        let hold = rig
            .app
            .world()
            .get::<ShipInventory>(rig.miner)
            .unwrap()
            .clone();
        rig.app.world_mut().despawn(rig.miner);
        rig.miner = rig.spawn_miner(assignment, hold);
        rig.at(0.0);
        assert_eq!(
            rig.order(),
            rig.home_order(),
            "a thawed full hold flies home"
        );

        rig.app.world_mut().despawn(rig.rock);
        rig.capture();
        rig.report();
        rig.at(1.0);
        assert_eq!(rig.held(rig.station), HOLD_UNITS, "the cargo still lands");
        rig.at(1.0 + WORKER_DWELL);
        rig.undock();
        rig.at(2.0 + WORKER_DWELL);
        assert_eq!(rig.order(), None);
        assert_eq!(
            rig.app
                .world()
                .get::<StationAssignment>(rig.miner)
                .map(|assignment| assignment.run.clone()),
            Some(WorkerRunType::Idle),
            "a miner with no site flies no run"
        );
    }
}
