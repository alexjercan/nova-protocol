//! What feeds the player's [`Chart`] while the open world streams: the cells
//! the player enters, the stations and derelict hulls the player's sensors
//! find, each stamped with the [`WorldClock`] of the find, and what the
//! player sees at a station while docked there.
//!
//! The chart, the player's [`Jobs`], the [`JobPostings`], the
//! [`StationVisits`], the player's [`CivilizationRelations`] and the role
//! goal's [`GoalRecord`] are cleared with the frozen ledger, in
//! `NovaWorldSystems::Cleanup`, so a New Game, a Retry, an unload or a
//! replaced scenario starts new ones. A Load puts the saved records back
//! after that clear, on the frame the world arms.

use bevy::prelude::*;
use nova_events::prelude::GeneratedBodyId;
use nova_gameplay::prelude::{
    Chart, ChartExtent, ChartSectorEdge, CivilizationId, CivilizationRelations, DerelictShipMarker,
    Encounters, GoalProgress, GoalRecord, JobPostings, Jobs, OwnedStationMarker,
    PlayerSpaceshipMarker, ShipInventory, StationMarker, StationStorage, StationSummary,
    StationVisits, TraderMarket, WorldClock,
};
use nova_ship::prelude::{DockedShip, DockingConnection, SensorContacts};
use nova_world::prelude::{
    CurrentSector, SectorClusterTypes, SectorPlanetoids, SectorRoot, WorldConfig,
};

use crate::NovaLayeredWorld;

/// Forget the chart, the jobs, the job postings, the station visits, the
/// civilization relations, the encounters and the role goal's record and progress on every
/// frame `Cleanup` drops the frozen ledger, and keep [`ChartSectorEdge`] on
/// the armed world's edge and [`ChartExtent`] on its extent.
#[expect(
    clippy::too_many_arguments,
    reason = "one system clearing every session record the ledger owns"
)]
pub(crate) fn clear_chart(
    mut commands: Commands,
    config: Option<Res<WorldConfig<NovaLayeredWorld>>>,
    (edge, extent): (Option<Res<ChartSectorEdge>>, Option<Res<ChartExtent>>),
    mut chart: ResMut<Chart>,
    mut jobs: ResMut<Jobs>,
    mut postings: ResMut<JobPostings>,
    mut visits: ResMut<StationVisits>,
    mut relations: ResMut<CivilizationRelations>,
    mut goal: ResMut<GoalRecord>,
    mut progress: ResMut<GoalProgress>,
    mut encounters: ResMut<Encounters>,
) {
    if *encounters != Encounters::default() {
        *encounters = Encounters::default();
    }
    if !chart.is_empty() {
        chart.clear();
    }
    if !jobs.is_empty() {
        jobs.clear();
    }
    if !postings.is_empty() {
        postings.clear();
    }
    if !visits.is_empty() {
        visits.clear();
    }
    if !relations.is_empty() {
        relations.clear();
    }
    // The whole record, not the stamp alone: an unmet goal still carries
    // its count of hulls taken.
    if *goal != GoalRecord::default() {
        goal.clear();
    }
    if !progress.is_empty() {
        *progress = GoalProgress::default();
    }
    let armed = config.as_ref().map(|config| config.sector_edge);
    let shown = edge.map(|edge| edge.0);
    if armed != shown {
        match armed {
            Some(edge) => commands.insert_resource(ChartSectorEdge(edge)),
            None => commands.remove_resource::<ChartSectorEdge>(),
        }
    }
    let armed = config.as_deref().map(|config| config.generator.extent());
    if armed != extent.as_deref().map(|extent| &extent.0) {
        match armed {
            Some(extent) => commands.insert_resource(ChartExtent(extent.clone())),
            None => commands.remove_resource::<ChartExtent>(),
        }
    }
}

/// Record the cell the player stands in, with its cluster types and planetoid
/// count, once its root is live. A cell the player crosses before its root
/// spawns is recorded on the first frame the root stands while the player is
/// still in it. A cell outside the world's extent is empty space, never charted.
pub(crate) fn chart_visited_cell(
    current: Res<CurrentSector>,
    config: Res<WorldConfig<NovaLayeredWorld>>,
    roots: Query<(&SectorRoot, &SectorClusterTypes, &SectorPlanetoids)>,
    clock: Res<WorldClock>,
    mut chart: ResMut<Chart>,
) {
    let coord = current.0;
    if chart.has_visited(coord) || !config.generator.extent().contains(coord) {
        return;
    }
    let Some((_, clusters, planetoids)) = roots.iter().find(|(root, ..)| root.0 == coord) else {
        return;
    };
    let planetoids = planetoids.0.len() as u32;
    info!(
        "nova_world_base: the chart records {coord} with clusters {:?} and {planetoids} planetoids",
        clusters.0
    );
    chart.visit(coord, clusters.0.clone(), planetoids, clock.play_seconds);
}

/// Record every generated station and derelict hull the player's sensors
/// see this frame, and meet the keeper of every living station seen. A
/// wreck fragment and a destroyed root wear no generated id, so they are
/// never found.
pub(crate) fn chart_sensor_finds(
    player: Query<&SensorContacts, With<PlayerSpaceshipMarker>>,
    bodies: Query<
        (
            &GeneratedBodyId,
            Has<StationMarker>,
            Has<DerelictShipMarker>,
            Has<OwnedStationMarker>,
            Option<&TraderMarket>,
        ),
        Or<(With<StationMarker>, With<DerelictShipMarker>)>,
    >,
    clock: Res<WorldClock>,
    mut chart: ResMut<Chart>,
    mut relations: ResMut<CivilizationRelations>,
) {
    let Ok(contacts) = player.single() else {
        return;
    };
    for contact in contacts.iter() {
        let Ok((id, station, derelict, owned, market)) = bodies.get(contact.entity) else {
            continue;
        };
        if station {
            let civilization = market.map(|market| market.civilization);
            if chart.station(id).is_none() {
                info!("nova_world_base: the chart finds the station '{id}'");
                chart.find_station(id, derelict, owned, civilization, clock.play_seconds);
            }
            if let Some(civilization) = civilization.filter(|_| !derelict) {
                meet(&mut relations, civilization);
            }
        } else if chart.wreck(id).is_none() {
            info!("nova_world_base: the chart finds the wreck '{id}'");
            chart.find_wreck(id, clock.play_seconds);
        }
    }
}

/// Meet `civilization`, touching the table only when it was not met, so a
/// sensor sweep of known stations leaves it unchanged.
fn meet(relations: &mut ResMut<CivilizationRelations>, civilization: CivilizationId) {
    if !relations.met().contains(&civilization) {
        info!("nova_world_base: the player meets {}", civilization.name());
        relations.meet(civilization);
    }
}

/// The station the player was docked to on the last frame.
#[derive(Default)]
pub(crate) struct LastDockedStation(Option<Entity>);

/// Write the summary of the station the player is docked to: on the dock,
/// whenever its hold or storage changes or the player buys it while docked,
/// and once more on the undock from the station as it was left. A dock at a
/// living station meets its keeper.
#[expect(
    clippy::type_complexity,
    reason = "a station's identity, ownership, hold and storage in one query"
)]
pub(crate) fn chart_docked_station(
    player: Query<Option<&DockedShip>, With<PlayerSpaceshipMarker>>,
    connections: Query<&DockingConnection>,
    stations: Query<
        (
            &GeneratedBodyId,
            Option<&Name>,
            Has<DerelictShipMarker>,
            Has<OwnedStationMarker>,
            Option<&TraderMarket>,
            Ref<ShipInventory>,
            Ref<StationStorage>,
        ),
        With<StationMarker>,
    >,
    mut last: Local<LastDockedStation>,
    clock: Res<WorldClock>,
    mut chart: ResMut<Chart>,
    mut relations: ResMut<CivilizationRelations>,
) {
    let Ok(docked) = player.single() else {
        last.0 = None;
        return;
    };
    let partner = docked
        .and_then(|docked| connections.get(docked.connection).ok())
        .map(|connection| {
            if player.contains(connection.first_ship) {
                connection.second_ship
            } else {
                connection.first_ship
            }
        })
        .filter(|partner| stations.contains(*partner));
    let (station, changed) = match (partner, last.0) {
        (Some(partner), Some(previous)) if partner == previous => (Some(partner), false),
        (Some(partner), _) => (Some(partner), true),
        (None, Some(previous)) => (Some(previous), true),
        (None, None) => (None, false),
    };
    last.0 = partner;
    let Some(Ok((id, name, derelict, owned, market, hold, storage))) =
        station.map(|station| stations.get(station))
    else {
        return;
    };
    if let Some(market) = market.filter(|_| !derelict) {
        meet(&mut relations, market.civilization);
    }
    // A buy lands the marker, the side and the name together, so a station
    // the chart does not yet hold as owned is recorded again.
    let bought = chart.station(id).is_some_and(|known| known.owned != owned);
    if !changed && !bought && !hold.is_changed() && !storage.is_changed() {
        return;
    }
    let summary = StationSummary {
        name: name.map_or_else(|| id.to_string(), |name| name.as_str().to_string()),
        stock: hold
            .stacks()
            .map(|(item, count)| (item.clone(), count))
            .collect(),
        stored: storage
            .stacks()
            .map(|(item, count)| (item.clone(), count))
            .collect(),
    };
    if chart.station(id).is_some_and(|known| {
        known.summary.as_ref() == Some(&summary)
            && known.derelict == derelict
            && known.owned == owned
    }) {
        return;
    }
    info!(
        "nova_world_base: the chart records the station '{id}' as last seen: {} stock stack(s), \
         {} stored stack(s)",
        summary.stock.len(),
        summary.stored.len()
    );
    let civilization = market.map(|market| market.civilization);
    chart.record_station(
        id,
        derelict,
        owned,
        civilization,
        summary,
        clock.play_seconds,
    );
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use nova_events::prelude::SectorCoord;
    use nova_gameplay::prelude::{ClusterType, GoalStepDesignId, Job, JobId, JobReward, JobType};
    use nova_ship::prelude::DockedHelmType;

    use super::*;

    /// A dock at a living station meets its keeper, and the keeper stays
    /// met after the undock; a dock at a dead station meets no one.
    #[test]
    fn a_dock_at_a_living_station_meets_its_keeper_and_a_dead_one_meets_no_one() {
        let mut app = App::new();
        app.init_resource::<Chart>();
        app.init_resource::<CivilizationRelations>();
        app.init_resource::<WorldClock>();
        app.add_systems(Update, chart_docked_station);
        let civilization = |x: i32| CivilizationId {
            world_seed: 7,
            node: [x, 0, 0],
        };
        let station = |app: &mut App, stem: &str, x: i32, dead: bool| {
            let mut station = app.world_mut().spawn((
                StationMarker,
                GeneratedBodyId::new(SectorCoord::ORIGIN, stem, 0),
                ShipInventory::default(),
                StationStorage::default(),
                TraderMarket {
                    cluster: ClusterType::RockOnly,
                    civilization: civilization(x),
                    role_preference: [1.0; 4],
                    target: BTreeMap::new(),
                },
            ));
            if dead {
                station.insert(DerelictShipMarker);
            }
            station.id()
        };
        let living = station(&mut app, "living", 1, false);
        let dead = station(&mut app, "dead", 2, true);
        let player = app.world_mut().spawn(PlayerSpaceshipMarker).id();
        let dock = |app: &mut App, station: Entity| {
            let world = app.world_mut();
            let connection = world
                .spawn(DockingConnection {
                    first_ship: player,
                    first_section: player,
                    second_ship: station,
                    second_section: station,
                    helm: DockedHelmType::Station(station),
                    measurement_fault: false,
                })
                .id();
            world.entity_mut(player).insert(DockedShip {
                connection,
                helm: Quat::IDENTITY,
                drives: false,
            });
            app.update();
            let world = app.world_mut();
            world.entity_mut(player).remove::<DockedShip>();
            world.despawn(connection);
            app.update();
        };

        dock(&mut app, dead);
        assert!(
            app.world()
                .resource::<CivilizationRelations>()
                .met()
                .is_empty(),
            "a dead station meets no one"
        );
        dock(&mut app, living);
        assert_eq!(
            app.world()
                .resource::<CivilizationRelations>()
                .met()
                .iter()
                .copied()
                .collect::<Vec<_>>(),
            [civilization(1)],
            "the living station's keeper is met and stays met after the undock"
        );
    }

    /// The frame `Cleanup` drops a world, as a New Game or a Retry does,
    /// the next one opens with an empty goal record and no dropped job:
    /// an unmet goal's count of hulls taken goes with the world that
    /// counted it, and so does the id of a job the player dropped while
    /// holding and completing no other.
    #[test]
    fn a_new_world_opens_with_no_hull_taken_and_no_dropped_job() {
        let mut app = App::new();
        app.init_resource::<Chart>();
        app.init_resource::<Jobs>();
        app.init_resource::<JobPostings>();
        app.init_resource::<StationVisits>();
        app.init_resource::<CivilizationRelations>();
        app.init_resource::<GoalRecord>();
        app.init_resource::<GoalProgress>();
        app.init_resource::<Encounters>();
        app.add_systems(Update, clear_chart);

        let station = GeneratedBodyId::new(SectorCoord::ORIGIN, "cluster_0_0_0_station", 0);
        let dropped = Job {
            job_id: None,
            item_ask_cr: 0,
            target_sections: 0,
            id: JobId::slot(station.clone(), 0, 0),
            kind: JobType::Delivery {
                item: "ore".into(),
                count: 4,
            },
            target: station,
            leg_m: 0,
            threat: 0,
            reward: JobReward::flat(100),
        };
        let world = app.world_mut();
        world.resource_mut::<GoalRecord>().hulls_taken = 2;
        let mut jobs = world.resource_mut::<Jobs>();
        jobs.accept(dropped.clone());
        jobs.drop(&dropped.id);
        assert_eq!(
            world
                .resource::<GoalRecord>()
                .met_at(&[GoalStepDesignId::from("bounties")]),
            None
        );

        app.update();

        assert_eq!(
            *app.world().resource::<GoalRecord>(),
            GoalRecord::default(),
            "the unmet record's count of hulls taken is gone"
        );
        assert!(
            !app.world().resource::<Jobs>().is_dropped(&dropped.id),
            "the dropped job's id is gone"
        );
    }
}
