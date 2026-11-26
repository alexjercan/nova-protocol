//! The detectors: each turns an event or a state edge the owning crates
//! already raise into a [`LessonSignal`]. Each signal is the player's own.

use bevy::prelude::*;
use nova_gameplay::prelude::*;
use nova_interface::prelude::InterfacePaneType;
use nova_scenario::prelude::{OpenWorldSession, StationBerth};
use nova_ship::prelude::*;
use nova_training::prelude::LessonSignalType;
use nova_world_base::prelude::{FleetOrderCommand, StationLedgerCommand};

use super::{LessonCueSystems, LessonSignal};

/// The state edges the detectors compare against, cleared with the run.
#[derive(Resource, Default, Debug)]
pub(crate) struct LessonCueWatch {
    /// The living station a lock of the player's held last frame.
    locked_station: Option<Entity>,
    /// The hull the player ship was docked with last frame.
    dock_partner: Option<Entity>,
    /// The pane the open interface showed last frame; `None` while closed.
    open_pane: Option<InterfacePaneType>,
    /// Whether the player ship was stranded last frame.
    stranded: bool,
}

/// Add every detector: the observers, and the state systems in
/// [`LessonCueSystems::Detect`].
pub(crate) fn add_detectors(app: &mut App) {
    app.add_observer(signal_on::<JobAccepted>(LessonSignalType::JobAccepted));
    app.add_observer(signal_on::<JobDone>(LessonSignalType::JobDone));
    app.add_observer(signal_on::<JobHandedIn>(LessonSignalType::JobHandedIn));
    app.add_observer(signal_on::<GoalStepDone>(LessonSignalType::GoalStepMet));
    app.add_observer(signal_on::<GoalStepHandedIn>(
        LessonSignalType::GoalStepHandedIn,
    ));
    app.add_observer(signal_stance_steps);
    app.add_observer(signal_station_docks);
    app.add_observer(signal_rescue_calls);
    app.add_systems(
        Update,
        (
            watch_locks,
            watch_dock_partner,
            watch_panes,
            watch_new_bodies,
            watch_started_jobs,
            watch_commands,
            watch_stranded,
        )
            .in_set(LessonCueSystems::Detect),
    );
    // After every `Update` pane system pushed this frame's deals, and before
    // the fixed tick drains them; `Apply` reads the signal next frame.
    app.add_systems(
        PostUpdate,
        watch_deals.run_if(in_state(GameStates::Playing)),
    );
}

/// An observer that raises `signal` for every `E`.
fn signal_on<E: Event>(signal: LessonSignalType) -> impl FnMut(On<E>, MessageWriter<LessonSignal>) {
    move |_: On<E>, mut signals: MessageWriter<LessonSignal>| {
        signals.write(LessonSignal(signal));
    }
}

/// A stance's rank, low to high.
fn stance_rank(stance: StanceType) -> u8 {
    match stance {
        StanceType::Enemy => 0,
        StanceType::Neutral => 1,
        StanceType::Ally => 2,
    }
}

/// A stance step down raises `StanceDropped`, a step up `StanceRaised`.
fn signal_stance_steps(changed: On<StanceChanged>, mut signals: MessageWriter<LessonSignal>) {
    let StanceChanged(step) = *changed;
    let (from, to) = (stance_rank(step.from), stance_rank(step.to));
    if to < from {
        signals.write(LessonSignal(LessonSignalType::StanceDropped));
    } else if to > from {
        signals.write(LessonSignal(LessonSignalType::StanceRaised));
    }
}

/// A paid hull buy, worker buy, worker hire or station buy raises
/// `StationDeal`, read off the player ship's reports as the pane pushes
/// them. The `On ... Bought` game events fire only once the fixed tick
/// drains the reports, and the open interface holds the fixed tick, so
/// they would complete the lesson only when the player closed the pane. A
/// report is pushed only once its price is paid, so a refused deal raises
/// nothing.
fn watch_deals(
    ships: Query<
        &ShipInventoryReports,
        (With<PlayerSpaceshipMarker>, Changed<ShipInventoryReports>),
    >,
    mut signals: MessageWriter<LessonSignal>,
) {
    let dealt = ships.iter().flat_map(|reports| &reports.0).any(|report| {
        matches!(
            report,
            ShipInventoryReport::ShipBought { .. }
                | ShipInventoryReport::EscortBought { .. }
                | ShipInventoryReport::EscortHired { .. }
                | ShipInventoryReport::StationBought { .. }
        )
    });
    if dealt {
        signals.write(LessonSignal(LessonSignalType::StationDeal));
    }
}

/// A DOCK that clamps the player ship to a living station raises
/// `StationDocked`. A restored dock fires no [`DockClamped`].
fn signal_station_docks(
    clamped: On<DockClamped>,
    ports: Query<&ChildOf>,
    players: Query<(), (With<PlayerSpaceshipMarker>, With<SpaceshipRootMarker>)>,
    stations: Query<(), LivingStation>,
    mut signals: MessageWriter<LessonSignal>,
) {
    let Ok(port) = ports.get(clamped.entity) else {
        return;
    };
    if players.contains(port.parent()) && stations.contains(clamped.partner) {
        signals.write(LessonSignal(LessonSignalType::StationDocked));
    }
}

/// An SOS the player ship called raises `RescueCalled`.
fn signal_rescue_calls(
    added: On<Add<ShipRescueCall>>,
    players: Query<(), With<PlayerSpaceshipMarker>>,
    mut signals: MessageWriter<LessonSignal>,
) {
    if players.contains(added.entity) {
        signals.write(LessonSignal(LessonSignalType::RescueCalled));
    }
}

/// A living station: not dead, not neutralized.
type LivingStation = (
    With<StationMarker>,
    Without<DerelictShipMarker>,
    Without<NeutralizedMarker>,
);

/// The player ship root, with its locks and its dock.
type PlayerShip<'a> = (
    Entity,
    Option<&'a TravelLock>,
    Option<&'a CombatLock>,
    Option<&'a DockedShip>,
);

/// A travel or combat lock that settles on a living station raises
/// `StationLocked`, once per station locked.
fn watch_locks(
    players: Query<PlayerShip, (With<PlayerSpaceshipMarker>, With<SpaceshipRootMarker>)>,
    stations: Query<(), LivingStation>,
    mut watch: ResMut<LessonCueWatch>,
    mut signals: MessageWriter<LessonSignal>,
) {
    let locked = players.single().ok().and_then(|(_, travel, combat, _)| {
        [
            combat.and_then(|lock| lock.0),
            travel.and_then(|lock| lock.0),
        ]
        .into_iter()
        .flatten()
        .find(|target| stations.contains(*target))
    });
    if locked.is_some() && locked != watch.locked_station {
        signals.write(LessonSignal(LessonSignalType::StationLocked));
    }
    watch.locked_station = locked;
}

/// The hull the player ship is docked with: each time it changes, a living
/// station with a job board raises `JobBoardDocked`, and a derelict or a
/// neutralized hull that is not a living station raises `WreckDocked`.
fn watch_dock_partner(
    players: Query<PlayerShip, (With<PlayerSpaceshipMarker>, With<SpaceshipRootMarker>)>,
    connections: Query<&DockingConnection>,
    boards: Query<(), (With<JobBoard>, LivingStation)>,
    hulls: Query<
        (
            Has<LootableShipMarker>,
            Has<NeutralizedMarker>,
            Has<StationMarker>,
            Has<DerelictShipMarker>,
        ),
        With<SpaceshipRootMarker>,
    >,
    mut watch: ResMut<LessonCueWatch>,
    mut signals: MessageWriter<LessonSignal>,
) {
    let partner = players.single().ok().and_then(|(player, _, _, docked)| {
        let connection = connections.get(docked?.connection).ok()?;
        Some(if connection.first_ship == player {
            connection.second_ship
        } else {
            connection.first_ship
        })
    });
    if partner == watch.dock_partner {
        return;
    }
    watch.dock_partner = partner;
    let Some(partner) = partner else {
        return;
    };
    if boards.contains(partner) {
        signals.write(LessonSignal(LessonSignalType::JobBoardDocked));
    }
    if let Ok((lootable, neutralized, station, derelict)) = hulls.get(partner) {
        let living_station = station && !derelict && !neutralized;
        if (lootable || neutralized) && !living_station {
            signals.write(LessonSignal(LessonSignalType::WreckDocked));
        }
    }
}

/// The interface opening on, or switching to, the Management or the
/// Inventory pane raises `ManagementOpened` or `InventoryOpened`.
fn watch_panes(
    pause: Option<Res<State<PauseStates>>>,
    pane: Option<Res<InterfacePaneType>>,
    mut watch: ResMut<LessonCueWatch>,
    mut signals: MessageWriter<LessonSignal>,
) {
    let open = pause
        .is_some_and(|pause| *pause.get() == PauseStates::Interface)
        .then(|| pane.map(|pane| *pane))
        .flatten();
    if open != watch.open_pane {
        match open {
            Some(InterfacePaneType::Management) => {
                signals.write(LessonSignal(LessonSignalType::ManagementOpened));
            }
            Some(InterfacePaneType::Inventory) => {
                signals.write(LessonSignal(LessonSignalType::InventoryOpened));
            }
            _ => {}
        }
    }
    watch.open_pane = open;
}

/// A station that turns the player's raises `StationOwned`, and a ship
/// that joins the player's fleet `FleetJoined`.
fn watch_new_bodies(
    owned: Query<(), Added<OwnedStationMarker>>,
    fleet: Query<(), Added<PlayerFleetMarker>>,
    mut signals: MessageWriter<LessonSignal>,
) {
    if !owned.is_empty() {
        signals.write(LessonSignal(LessonSignalType::StationOwned));
    }
    if !fleet.is_empty() {
        signals.write(LessonSignal(LessonSignalType::FleetJoined));
    }
}

/// A craft or a strip the player ship starts raises `CraftStarted` or
/// `StripStarted`.
fn watch_started_jobs(
    crafts: Query<(), (Added<ShipCraftJob>, With<PlayerSpaceshipMarker>)>,
    strips: Query<(), (Added<HullStripJob>, With<PlayerSpaceshipMarker>)>,
    mut signals: MessageWriter<LessonSignal>,
) {
    if !crafts.is_empty() {
        signals.write(LessonSignal(LessonSignalType::CraftStarted));
    }
    if !strips.is_empty() {
        signals.write(LessonSignal(LessonSignalType::StripStarted));
    }
}

/// The player's orders: a change to an owned station's books raises
/// `StationBooksChanged`; a fleet order, a hire's Repeat or Dismiss, or an
/// Assign raises `FleetOrdered`. The Management pane's read of a station
/// (`Settle`) changes nothing and raises nothing.
fn watch_commands(
    mut ledger: MessageReader<StationLedgerCommand>,
    mut orders: MessageReader<FleetOrderCommand>,
    mut hires: MessageReader<HireContractCommand>,
    mut signals: MessageWriter<LessonSignal>,
) {
    for command in ledger.read() {
        match command {
            StationLedgerCommand::Settle { .. } => {}
            StationLedgerCommand::Assign { .. } => {
                signals.write(LessonSignal(LessonSignalType::StationBooksChanged));
                signals.write(LessonSignal(LessonSignalType::FleetOrdered));
            }
            _ => {
                signals.write(LessonSignal(LessonSignalType::StationBooksChanged));
            }
        }
    }
    if orders.read().count() + hires.read().count() > 0 {
        signals.write(LessonSignal(LessonSignalType::FleetOrdered));
    }
}

/// The open-world player ship turning stranded raises `Stranded`: undocked,
/// off a berth, with no working drive, flight computer or free docking port.
/// The same rule the Ship pane's Distress block shows by. A hull whose
/// sections have not spawned yet is not stranded: it has nothing to judge.
fn watch_stranded(world: &mut World) {
    let stranded = world.contains_resource::<OpenWorldSession>()
        && player_ship(world).is_some_and(|player| {
            let has_sections = world
                .get::<Children>(player)
                .into_iter()
                .flatten()
                .any(|child| world.get::<SectionMarker>(*child).is_some());
            has_sections
                && world.get::<DockedShip>(player).is_none()
                && world.get::<StationBerth>(player).is_none()
                && !stranded_reasons(stranded_facts(world, player)).is_empty()
        });
    let mut watch = world.resource_mut::<LessonCueWatch>();
    let turned = stranded && !watch.stranded;
    watch.stranded = stranded;
    if turned {
        world.write_message(LessonSignal(LessonSignalType::Stranded));
    }
}

/// The one player ship root, if there is exactly one.
fn player_ship(world: &mut World) -> Option<Entity> {
    world
        .query_filtered::<Entity, (With<PlayerSpaceshipMarker>, With<SpaceshipRootMarker>)>()
        .single(world)
        .ok()
}
