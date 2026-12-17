//! What derives the start role's goal progress while the open world streams,
//! and says when its current step is met.
//!
//! Charter progress is derived from completed catalog jobs and saved milestone facts.

use bevy::prelude::*;
use nova_events::prelude::GeneratedBodyId;
use nova_gameplay::prelude::{
    GameJobDesigns, GoalProgress, GoalRecord, GoalStepDone, Jobs, NeutralizedMarker,
    OwnedShipMarker, OwnedStationMarker, PlayerFleetMarker, PlayerSpaceshipMarker,
    SpaceshipRootMarker, StationAssignment, StationMarker,
};
use nova_scenario::prelude::{goal_progress, GameStartRoles, GoalFacts, OpenWorldSession};
use nova_world::prelude::{FrozenBodyType, FrozenSectors};

use crate::{relation::PlayerTakedown, station_ledger::StationLedgers};

/// Count a raid: a ship the player's ship or a fleet escort just took out
/// ([`PlayerTakedown::took_out`], the rule an offence is recorded by,
/// `relation::record_offence`), whatever its side, its civilization and its
/// relation, market or none: a trader, a patrol, a job's own raider, an
/// authored ship. Taken out is neutralized: the hull is beaten and stays,
/// the moment its [`NeutralizedMarker`] lands. Not a raid: a station (the
/// goal owns stations, it does not raid them); a ship that is the player's,
/// the player's ship, a fleet escort, an owned ship or a worker on the
/// books of a station the player owns ([`StationLedgers`]); a hull the
/// player hit once and left; a hull thawed already neutralized, which
/// names its attacker only after the thaw.
pub(crate) fn count_hull_taken(
    add: On<Add<NeutralizedMarker>>,
    hulls: Query<
        Option<(&GeneratedBodyId, &StationAssignment)>,
        (
            With<SpaceshipRootMarker>,
            Without<StationMarker>,
            Without<PlayerSpaceshipMarker>,
            Without<PlayerFleetMarker>,
            Without<OwnedShipMarker>,
        ),
    >,
    ledgers: Res<StationLedgers>,
    takedown: PlayerTakedown,
    mut record: ResMut<GoalRecord>,
) {
    let Ok(worker) = hulls.get(add.entity) else {
        return;
    };
    let owned_worker = worker.is_some_and(|(id, assignment)| {
        ledgers
            .get(&assignment.station)
            .is_some_and(|ledger| ledger.workers.contains_key(id))
    });
    if !owned_worker && takedown.took_out(add.entity) {
        record.hulls_taken = record.hulls_taken.saturating_add(1);
    }
}

/// Derive the session role's goal progress from the completed jobs, the
/// hulls the record counted and the player's owned stations every frame,
/// and raise [`GoalStepDone`] the frame the current step reads met.
///
/// `announced` is the current step and whether it read met the frame
/// before. A step is announced when it reads met as the current step and
/// did not the frame before: its line turned met, or a hand-in made it
/// current already met. The first frame a goal is derived (New Game, and a
/// Load, whose `Cleanup` cleared the progress) only records it. No session
/// or a role the catalog does not hold: the progress is empty and the
/// record is left as it is. Owned stations are read live and frozen; the
/// frozen ones are counted again only on a frame the frozen ledger changed
/// (a freeze, a thaw, a retired body, a Load), since the count walks every
/// frozen body.
#[expect(
    clippy::too_many_arguments,
    reason = "one system reading the session, the roles, the jobs, the job catalog, the owned stations live and frozen, the progress, the record, the announced step and the frozen count"
)]
pub(crate) fn track_role_goal(
    session: Option<Res<OpenWorldSession>>,
    roles: Res<GameStartRoles>,
    jobs: Res<Jobs>,
    designs: Res<GameJobDesigns>,
    owned: Query<(), With<OwnedStationMarker>>,
    frozen: Res<FrozenSectors>,
    mut progress: ResMut<GoalProgress>,
    record: Res<GoalRecord>,
    mut announced: Local<Option<(usize, bool)>>,
    mut frozen_owned: Local<Option<usize>>,
    mut commands: Commands,
) {
    let role = session
        .as_deref()
        .and_then(|session| roles.get_role(&session.role));
    let Some(role) = role else {
        if !progress.is_empty() {
            *progress = GoalProgress::default();
        }
        *announced = None;
        // A frame with no goal does not watch the ledger, so the count is
        // taken again when a goal comes back.
        *frozen_owned = None;
        return;
    };
    let frozen_owned = match *frozen_owned {
        Some(count) if !frozen.is_changed() => count,
        _ => {
            let count = frozen
                .iter()
                .flat_map(|(_, sector)| sector.bodies())
                .filter(|body| {
                    matches!(body.body(), FrozenBodyType::Station(station, _) if station.owned())
                })
                .count();
            *frozen_owned = Some(count);
            count
        }
    };
    let next = goal_progress(
        &role.name,
        &role.goal,
        &GoalFacts {
            completed: jobs.completed(),
            owned_stations: (owned.iter().count() + frozen_owned) as u64,
            designs: &designs,
            hulls_taken: u64::from(record.hulls_taken),
        },
    );
    let current = record.current(next.steps.iter().map(|step| &step.id));
    let ready = next
        .steps
        .get(current)
        .is_some_and(|step| step.line.is_met());
    let first = progress.is_empty();
    if !first && ready && *announced != Some((current, true)) {
        let step = &next.steps[current];
        info!(
            "nova_world_base: goal step {} of '{}' is met: {} {} / {}",
            current + 1,
            next.title,
            step.line.label,
            step.line.have,
            step.line.need
        );
        commands.trigger(GoalStepDone {
            step: current,
            reward_cr: step.reward_cr,
        });
    }
    *announced = Some((current, ready));
    if *progress != next {
        *progress = next;
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use nova_events::prelude::SectorCoord;
    use nova_gameplay::prelude::{
        CivilizationId, ClusterType, GoalLine, GoalPaidStep, Job, JobId, JobReward, JobType,
        TraderMarket,
    };

    use super::*;

    fn bounty(index: u32) -> Job {
        let id = GeneratedBodyId::new(SectorCoord::ORIGIN, "cluster_ship", index);
        Job {
            job_id: Some("base/raider_bounty".into()),
            item_ask_cr: 0,
            target_sections: 0,
            id: JobId::slot(id.clone(), 0, index),
            target: id.clone(),
            kind: JobType::Bounty {
                hull: id,
                hull_name: "Raider".into(),
            },
            leg_m: 0,
            threat: 0,
            reward: JobReward::flat(100),
        }
    }

    /// A raid is any ship the player's ship or a fleet escort neutralizes:
    /// a Neutral trader, an Enemy raider with no market, an Ally ship on the
    /// player's side each count one, as does a hull a fleet escort takes
    /// out. A station, a ship of the player's own (a fleet escort, an owned
    /// ship, a worker on an owned station's books), a hull another ship took
    /// out, a hull thawed already neutralized and a hull the player hit and
    /// left, neutralized after the attribution window, count none. A worker
    /// of a station the player does not own counts.
    #[test]
    fn any_ship_the_player_neutralizes_counts_one_raid() {
        use std::time::Duration;

        use nova_gameplay::prelude::{Allegiance, WorkerRunType};
        use nova_ship::prelude::{LastAttacker, LAST_ATTACKER_WINDOW};

        use crate::station_ledger::StationLedger;

        let owned_station = GeneratedBodyId::new(SectorCoord::ORIGIN, "cluster_station", 0);
        let other_station = GeneratedBodyId::new(SectorCoord::new(1, 0, 0), "cluster_station", 0);
        let booked = GeneratedBodyId::new(SectorCoord::ORIGIN, "cluster_ship", 0);
        let unbooked = GeneratedBodyId::new(SectorCoord::new(1, 0, 0), "cluster_ship", 0);
        let mut ledgers = StationLedgers::default();
        ledgers.open(owned_station.clone(), StationLedger::open(0.0));
        ledgers.enlist(&owned_station, booked.clone());

        let mut app = App::new();
        app.init_resource::<GoalRecord>();
        app.init_resource::<Time<Virtual>>();
        app.insert_resource(ledgers);
        app.add_observer(count_hull_taken);
        let market = || TraderMarket {
            cluster: ClusterType::RockOnly,
            civilization: CivilizationId {
                world_seed: 7,
                node: [0, 0, 0],
            },
            role_preference: [1.0; 4],
            target: BTreeMap::new(),
        };
        let worker = |station: &GeneratedBodyId| StationAssignment {
            station: station.clone(),
            run: WorkerRunType::Idle,
        };
        let world = app.world_mut();
        let player = world.spawn(PlayerSpaceshipMarker).id();
        let escort = world.spawn(PlayerFleetMarker).id();
        let stranger = world.spawn(SpaceshipRootMarker).id();
        let taken = |world: &World| world.resource::<GoalRecord>().hulls_taken;
        let hit_by = |world: &World, attacker: Entity| LastAttacker {
            attacker,
            at: world.resource::<Time<Virtual>>().elapsed_secs_f64(),
        };

        world.spawn((
            SpaceshipRootMarker,
            market(),
            Allegiance::Neutral,
            hit_by(world, player),
            NeutralizedMarker,
        ));
        assert_eq!(taken(world), 1, "a Neutral trader");
        world.spawn((
            SpaceshipRootMarker,
            Allegiance::Enemy,
            hit_by(world, player),
            NeutralizedMarker,
        ));
        assert_eq!(taken(world), 2, "an Enemy raider with no market");
        world.spawn((
            SpaceshipRootMarker,
            market(),
            Allegiance::Player,
            hit_by(world, player),
            NeutralizedMarker,
        ));
        assert_eq!(taken(world), 3, "an Ally ship on the player's side");
        world.spawn((
            SpaceshipRootMarker,
            hit_by(world, escort),
            NeutralizedMarker,
        ));
        assert_eq!(taken(world), 4, "a fleet escort's kill");
        world.spawn((
            SpaceshipRootMarker,
            unbooked,
            worker(&other_station),
            market(),
            hit_by(world, player),
            NeutralizedMarker,
        ));
        assert_eq!(
            taken(world),
            5,
            "a worker of a station the player does not own"
        );

        world.spawn((
            SpaceshipRootMarker,
            StationMarker,
            market(),
            hit_by(world, player),
            NeutralizedMarker,
        ));
        world.spawn((PlayerFleetMarker, hit_by(world, player), NeutralizedMarker));
        world.spawn((
            SpaceshipRootMarker,
            OwnedShipMarker,
            hit_by(world, player),
            NeutralizedMarker,
        ));
        world.spawn((
            SpaceshipRootMarker,
            booked,
            worker(&owned_station),
            hit_by(world, player),
            NeutralizedMarker,
        ));
        assert_eq!(
            taken(world),
            5,
            "a station, a fleet escort, an owned ship and an owned station's worker are no raid"
        );
        world.spawn((
            SpaceshipRootMarker,
            market(),
            hit_by(world, stranger),
            NeutralizedMarker,
        ));
        world.spawn((SpaceshipRootMarker, market(), NeutralizedMarker));
        assert_eq!(
            taken(world),
            5,
            "another ship's kill and a thawed wreck count none"
        );

        // The player hits a ship once and leaves; something nobody owns
        // takes it out after the window.
        let left = world
            .spawn((SpaceshipRootMarker, hit_by(world, player)))
            .id();
        world
            .resource_mut::<Time<Virtual>>()
            .advance_by(LAST_ATTACKER_WINDOW + Duration::from_secs(1));
        world.entity_mut(left).insert(NeutralizedMarker);
        assert_eq!(
            taken(world),
            5,
            "a ship neutralized after the window is not the player's"
        );
        let fresh = world
            .spawn((SpaceshipRootMarker, hit_by(world, player)))
            .id();
        world
            .resource_mut::<Time<Virtual>>()
            .advance_by(LAST_ATTACKER_WINDOW);
        world.entity_mut(fresh).insert(NeutralizedMarker);
        assert_eq!(taken(world), 6, "a ship neutralized inside the window is");
    }

    /// Every [`GoalStepDone`] raised, in order.
    #[derive(Resource, Default)]
    struct Announced(Vec<GoalStepDone>);

    /// `track_role_goal` over the fixture role (six bounties for 3,000 cr,
    /// then one station for 10,000 cr) in an open session, hearing every
    /// [`GoalStepDone`].
    fn tracking_app() -> App {
        use nova_scenario::prelude::StartingStation;

        let mut app = App::new();
        app.insert_resource(crate::test_support::fixture_roles());
        app.insert_resource(OpenWorldSession {
            seed: 42,
            role: crate::test_support::FIXTURE_ROLE_ID.into(),
            start: StartingStation {
                id: GeneratedBodyId::new(SectorCoord::ORIGIN, "cluster_station", 0),
                position: nova_events::prelude::Meters3::ZERO,
                spawn: nova_events::prelude::Meters3::ZERO,
            },
        });
        app.init_resource::<Jobs>();
        app.insert_resource(crate::test_support::fixture_job_designs());
        app.init_resource::<FrozenSectors>();
        app.init_resource::<GoalProgress>();
        app.init_resource::<GoalRecord>();
        app.init_resource::<Announced>();
        app.add_observer(|done: On<GoalStepDone>, mut heard: ResMut<Announced>| {
            heard.0.push(*done);
        });
        app.add_systems(Update, track_role_goal);
        app
    }

    /// Complete the bounty `index` named by a held Bounty.
    fn hand_in_bounty(app: &mut App, index: u32) {
        let job = bounty(index);
        let mut jobs = app.world_mut().resource_mut::<Jobs>();
        jobs.accept(job.clone());
        jobs.complete(&job.id);
    }

    fn heard(app: &App) -> Vec<usize> {
        app.world()
            .resource::<Announced>()
            .0
            .iter()
            .map(|done| done.step)
            .collect()
    }

    /// The step that turns met as the current one is announced once, with
    /// its reward; more work on a met step announces nothing more. A paid
    /// step hands over to the next, which is announced the frame it reads
    /// met: here at once, as the station was bought first. A Load, whose
    /// `Cleanup` empties the progress, and a world first derived with a
    /// step already met announce none.
    #[test]
    fn a_step_turning_met_raises_goal_step_done_once_and_a_load_raises_none() {
        let mut app = tracking_app();
        app.update();
        for index in 0..5 {
            hand_in_bounty(&mut app, index);
        }
        app.update();
        assert!(heard(&app).is_empty(), "5 of 6 bounties is short");
        let station = app.world_mut().spawn(OwnedStationMarker).id();
        hand_in_bounty(&mut app, 5);
        app.update();
        assert_eq!(
            app.world().resource::<Announced>().0,
            [GoalStepDone {
                step: 0,
                reward_cr: 3_000
            }]
        );
        hand_in_bounty(&mut app, 6);
        app.update();
        app.update();
        assert_eq!(heard(&app), [0], "a met step is announced once");

        // The pane hands step 1 in; step 2 reads met already.
        app.world_mut()
            .resource_mut::<GoalRecord>()
            .paid
            .push(GoalPaidStep {
                step: "bounties".into(),
                at: 0.0,
            });
        app.update();
        assert_eq!(heard(&app), [0, 1]);
        assert_eq!(
            app.world().resource::<GoalProgress>().steps[1].line,
            GoalLine::new("Stations owned", 1, 1)
        );

        // A Load: Cleanup empties the progress and puts back a record with
        // nothing paid, then the first derived frame reads step 1 met.
        app.world_mut().resource_mut::<Announced>().0.clear();
        *app.world_mut().resource_mut::<GoalProgress>() = GoalProgress::default();
        app.world_mut().resource_mut::<GoalRecord>().paid.clear();
        app.update();
        app.update();
        assert!(heard(&app).is_empty(), "a Load announces nothing");
        assert!(
            app.world().resource::<GoalProgress>().steps[0]
                .line
                .is_met(),
            "the loaded step reads met"
        );

        // Step 1 paid with no station owned: step 2 stands short until one
        // is bought.
        app.world_mut().despawn(station);
        app.world_mut()
            .resource_mut::<GoalRecord>()
            .paid
            .push(GoalPaidStep {
                step: "bounties".into(),
                at: 1.0,
            });
        app.update();
        assert!(heard(&app).is_empty(), "step 2 reads 0 / 1");
        app.world_mut().spawn(OwnedStationMarker);
        app.update();
        assert_eq!(heard(&app), [1], "a bought station meets step 2");
    }
}
