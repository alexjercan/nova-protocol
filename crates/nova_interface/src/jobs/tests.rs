//! The Jobs pane's handler, view and page tests.

use core::time::Duration;
use std::collections::BTreeMap;

use bevy::{asset::AssetPlugin, time::TimeUpdateStrategy, ui::UiGlobalTransform};
use nova_gameplay::test_support::test_items;
use nova_ship::prelude::*;
use nova_world_base::prelude::{CivilizationField, CivilizationStatusType};

use super::*;
use crate::{
    observe::VerbStateType,
    pointer_rig::{click_at, hear_ui_cues, pane_pointer_rig, settle, take_cues},
};

/// The job handler and the cue player on a manual real clock, with the
/// UI sound bank captured and no UI tree: the cue must not need the pane.
fn jobs_app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()));
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
        0.5,
    )));
    fit_jobs(&mut app);
    // The first frame advances the clock by nothing.
    app.update();
    app
}

/// Add the job handler, the cue player and all they read to `app`.
fn fit_jobs(app: &mut App) {
    app.insert_resource(test_items());
    app.init_resource::<JobsRuntime>();
    app.init_resource::<BalanceCountUp>();
    app.init_resource::<Chart>();
    app.init_resource::<Jobs>();
    app.init_resource::<JobPostings>();
    app.init_resource::<WorldClock>();
    app.init_resource::<CivilizationRelations>();
    app.add_message::<JobAcceptCommand>();
    app.add_message::<JobHandInCommand>();
    app.add_message::<JobDropCommand>();
    app.add_message::<JobOfferRefreshCommand>();
    app.add_systems(Update, (apply_job_commands, play_jobs_cue).chain());
    hear_ui_cues(app);
}

/// A living civilization whose seeded relation is Neutral: one step up is
/// Ally.
fn neutral_civilization() -> CivilizationId {
    for seed in 0..64u32 {
        let field = CivilizationField::new(seed);
        for x in -2..=2i32 {
            for y in -2..=2i32 {
                for z in -2..=2i32 {
                    let civilization = field.civilization([x, y, z]);
                    if civilization.status == CivilizationStatusType::Living
                        && civilization.relation == RelationType::Neutral
                    {
                        return civilization.id;
                    }
                }
            }
        }
    }
    panic!("no seed in [0, 64) holds a living Neutral civilization");
}

/// A player ship with 2,000 cr and 4 Iron ore docked at a living station
/// of `civilization` that posts jobs, holding that station's procurement
/// of 4 Iron ore for 146 cr. The civilization stands one hand-in short of
/// a step.
fn hand_in_fixture(app: &mut App, civilization: CivilizationId) -> (Entity, Job) {
    let items = test_items();
    let iron = ItemDesignId::from("base/IronOre");
    let station_id = GeneratedBodyId::new(SectorCoord::ORIGIN, "cluster_0_0_0_station", 0);
    let job = Job {
        job_id: None,
        item_ask_cr: 0,
        target_sections: 0,
        id: JobId::slot(station_id.clone(), 0, 0),
        kind: JobType::Delivery {
            item: iron.clone(),
            count: 4,
        },
        target: station_id.clone(),
        leg_m: 0,
        threat: 0,
        reward: JobReward::flat(146),
    };
    let world = app.world_mut();
    world.resource_mut::<Jobs>().accept(job.clone());
    let mut relations = world.resource_mut::<CivilizationRelations>();
    for _ in 1..MERIT_STEP {
        assert_eq!(
            record_merit(&mut relations, civilization, 0.0),
            None,
            "the fixture stops one merit short of a step"
        );
    }
    let player = world
        .spawn((
            SpaceshipRootMarker,
            PlayerSpaceshipMarker,
            // The hull read (`PlayerHull`) asks for a placed root.
            Transform::default(),
            ShipDesignSections::default(),
            ShipCredits(2_000),
            ShipInventoryReports::default(),
            ShipInventory::new(&items, 100_000, [(iron, 4)]),
        ))
        .id();
    let station = world
        .spawn((
            StationMarker,
            station_id,
            StationBuilds(Vec::new()),
            JobBoard(Vec::new()),
            TraderMarket {
                cluster: ClusterType::RockOnly,
                civilization,
                role_preference: [1.0; 4],
                target: BTreeMap::new(),
            },
            ShipCredits(10_000),
            ShipInventoryReports::default(),
        ))
        .id();
    let connection = world
        .spawn(DockingConnection {
            first_ship: player,
            first_section: Entity::PLACEHOLDER,
            second_ship: station,
            second_section: Entity::PLACEHOLDER,
            helm: DockedHelmType::Neutral,
            measurement_fault: false,
        })
        .id();
    world.entity_mut(player).insert(DockedShip {
        connection,
        helm: Quat::IDENTITY,
        drives: false,
    });
    (player, job)
}

/// A hand-in pays the reward, completes the job and plays the payout cue
/// once, with no click; the frame after is silent.
#[test]
fn a_hand_in_pays_completes_the_job_and_plays_the_payout_cue_once_with_no_click() {
    let civilization = neutral_civilization();
    let mut app = jobs_app();
    let (player, job) = hand_in_fixture(&mut app, civilization);

    app.world_mut()
        .write_message(JobHandInCommand { id: job.id.clone() });
    app.update();
    assert_eq!(
        app.world().get::<ShipCredits>(player),
        Some(&ShipCredits(2_146))
    );
    assert!(app.world().resource::<Jobs>().is_completed(&job.id));
    assert_eq!(take_cues(&mut app), [UiSfx::Payout]);
    app.update();
    assert!(take_cues(&mut app).is_empty(), "the cue plays once");
}

/// A station with no credits still pays a hand-in its whole reward, and its
/// balance neither moves nor reports a change: the station pays nothing. A
/// second request, in the same frame or later, pays nothing again.
#[test]
fn an_empty_station_pays_a_hand_in_in_full_once_and_keeps_its_balance() {
    #[derive(Resource, Default)]
    struct HandedIn(u32);

    let mut app = jobs_app();
    app.init_resource::<HandedIn>();
    app.add_observer(|_: On<JobHandedIn>, mut handed_in: ResMut<HandedIn>| {
        handed_in.0 += 1;
    });
    let (player, job) = hand_in_fixture(&mut app, neutral_civilization());
    let world = app.world_mut();
    let station = world
        .query_filtered::<Entity, With<StationMarker>>()
        .single(world)
        .expect("the fixture spawns one station");
    world.get_mut::<ShipCredits>(station).unwrap().0 = 0;

    for _ in 0..2 {
        app.world_mut()
            .write_message(JobHandInCommand { id: job.id.clone() });
    }
    app.update();
    app.world_mut()
        .write_message(JobHandInCommand { id: job.id.clone() });
    app.update();

    let world = app.world();
    assert_eq!(world.get::<ShipCredits>(player), Some(&ShipCredits(2_146)));
    assert!(matches!(
        world
            .get::<ShipInventoryReports>(player)
            .unwrap()
            .0
            .as_slice(),
        [ShipInventoryReport::CreditsChanged {
            previous_cr: 2_000,
            current_cr: 2_146,
            cause: CreditChangeCauseType::JobReward,
        }]
    ));
    assert_eq!(world.get::<ShipCredits>(station), Some(&ShipCredits(0)));
    assert!(world
        .get::<ShipInventoryReports>(station)
        .unwrap()
        .0
        .is_empty());
    assert!(world.resource::<Jobs>().is_completed(&job.id));
    assert_eq!(world.resource::<HandedIn>().0, 1);
}

/// An accept while undocked buzzes once; the frame after is silent.
#[test]
fn a_refused_accept_buzzes_once() {
    let mut app = jobs_app();
    let id = JobId::slot(
        GeneratedBodyId::new(SectorCoord::ORIGIN, "cluster_0_0_0_station", 0),
        0,
        0,
    );

    app.world_mut().write_message(JobAcceptCommand { id });
    app.update();
    assert_eq!(take_cues(&mut app), [UiSfx::EditorDeny]);
    app.update();
    assert!(take_cues(&mut app).is_empty(), "the cue plays once");
}

/// A drop of a job the player no longer holds buzzes once and changes no
/// record.
#[test]
fn a_drop_of_a_job_no_longer_held_is_refused_and_changes_nothing() {
    let mut app = jobs_app();
    let id = JobId::slot(
        GeneratedBodyId::new(SectorCoord::ORIGIN, "cluster_0_0_0_station", 0),
        0,
        0,
    );

    app.world_mut()
        .write_message(JobDropCommand { id: id.clone() });
    app.update();
    assert!(!app.world().resource::<Jobs>().is_dropped(&id));
    assert_eq!(take_cues(&mut app), [UiSfx::EditorDeny]);
    app.update();
    assert!(take_cues(&mut app).is_empty(), "the cue plays once");
}

/// A player ship holding a Distress job at a fresh station's board slot
/// 0, with `own_cr` credits and the reports queue a credit change needs;
/// docked there with `station_cr` credits when `docked`, else free in
/// space. Distress asks nothing of the hold, so a drop fixture needs no
/// goods.
fn drop_fixture(
    app: &mut App,
    own_cr: u32,
    station_cr: u32,
    docked: bool,
) -> (Entity, Option<Entity>, Job) {
    let station_id = GeneratedBodyId::new(SectorCoord::ORIGIN, "cluster_0_0_0_station", 0);
    let caller = GeneratedBodyId::new(SectorCoord::ORIGIN, "job_caller", 0);
    let job = Job {
        job_id: None,
        item_ask_cr: 0,
        target_sections: 0,
        id: JobId::slot(station_id.clone(), 0, 0),
        kind: JobType::Distress { caller },
        target: station_id.clone(),
        leg_m: 0,
        threat: 0,
        reward: JobReward::flat(146),
    };
    let world = app.world_mut();
    world.resource_mut::<Jobs>().accept(job.clone());
    let player = world
        .spawn((
            SpaceshipRootMarker,
            PlayerSpaceshipMarker,
            ShipDesignSections::default(),
            ShipCredits(own_cr),
            ShipInventoryReports::default(),
        ))
        .id();
    if !docked {
        return (player, None, job);
    }
    let station = world
        .spawn((
            StationMarker,
            station_id,
            StationBuilds(Vec::new()),
            JobBoard(Vec::new()),
            ShipCredits(station_cr),
            ShipInventoryReports::default(),
        ))
        .id();
    let connection = world
        .spawn(DockingConnection {
            first_ship: player,
            first_section: Entity::PLACEHOLDER,
            second_ship: station,
            second_section: Entity::PLACEHOLDER,
            helm: DockedHelmType::Neutral,
            measurement_fault: false,
        })
        .id();
    world.entity_mut(player).insert(DockedShip {
        connection,
        helm: Quat::IDENTITY,
        drives: false,
    });
    (player, Some(station), job)
}

/// A player ship with `own_cr` credits docked at a fresh station with
/// `station_cr` credits that posts jobs, holding no job: the slot the
/// refresh tests act on names an unheld Distress offer there.
fn offer_fixture(app: &mut App, own_cr: u32, station_cr: u32) -> (Entity, Entity, Job) {
    let station_id = GeneratedBodyId::new(SectorCoord::ORIGIN, "cluster_0_0_0_station", 0);
    let caller = GeneratedBodyId::new(SectorCoord::ORIGIN, "job_caller", 0);
    let job = Job {
        job_id: None,
        item_ask_cr: 0,
        target_sections: 0,
        id: JobId::slot(station_id.clone(), 0, 0),
        kind: JobType::Distress { caller },
        target: station_id.clone(),
        leg_m: 0,
        threat: 0,
        reward: JobReward::flat(146),
    };
    let world = app.world_mut();
    let player = world
        .spawn((
            SpaceshipRootMarker,
            PlayerSpaceshipMarker,
            ShipDesignSections::default(),
            ShipCredits(own_cr),
            ShipInventoryReports::default(),
        ))
        .id();
    let station = world
        .spawn((
            StationMarker,
            station_id,
            StationBuilds(Vec::new()),
            JobBoard(Vec::new()),
            ShipCredits(station_cr),
            ShipInventoryReports::default(),
        ))
        .id();
    let connection = world
        .spawn(DockingConnection {
            first_ship: player,
            first_section: Entity::PLACEHOLDER,
            second_ship: station,
            second_section: Entity::PLACEHOLDER,
            helm: DockedHelmType::Neutral,
            measurement_fault: false,
        })
        .id();
    world.entity_mut(player).insert(DockedShip {
        connection,
        helm: Quat::IDENTITY,
        drives: false,
    });
    (player, station, job)
}

/// Post `job` at its station's slot 0 with two filler slots, so
/// [`JobPostings::slot`] reads its posting current.
fn post_current(app: &mut App, job: &Job) {
    let iron = ItemDesignId::from("base/IronOre");
    let filler = |slot: u32| Job {
        job_id: None,
        item_ask_cr: 0,
        target_sections: 0,
        id: JobId::slot(job.id.poster.clone(), slot, 0),
        kind: JobType::Delivery {
            item: iron.clone(),
            count: 1,
        },
        target: job.id.poster.clone(),
        leg_m: 0,
        threat: 0,
        reward: JobReward::flat(10),
    };
    app.world_mut()
        .resource_mut::<JobPostings>()
        .post(vec![job.clone(), filler(1), filler(2)], 0.0);
}

/// An offer refresh of a current, unheld board offer docked at the
/// issuing station moves the fee from the player to the station in one
/// frame, queues a `JobRefresh` report on each side and marks the slot
/// for a refresh; the offer is not held, since it was never accepted.
#[test]
fn an_offer_refresh_moves_the_fee_atomically_with_both_reports_and_marks_the_slot() {
    let mut app = jobs_app();
    let (player, station, job) = offer_fixture(&mut app, 2_000, 10_000);
    post_current(&mut app, &job);

    app.world_mut()
        .write_message(JobOfferRefreshCommand { id: job.id.clone() });
    app.update();

    let world = app.world();
    assert_eq!(world.get::<ShipCredits>(player), Some(&ShipCredits(1_900)));
    assert_eq!(
        world.get::<ShipCredits>(station),
        Some(&ShipCredits(10_100))
    );
    assert!(matches!(
        world.get::<ShipInventoryReports>(player).unwrap().0.last(),
        Some(ShipInventoryReport::CreditsChanged {
            current_cr: 1_900,
            cause: CreditChangeCauseType::JobRefresh,
            ..
        })
    ));
    assert!(matches!(
        world.get::<ShipInventoryReports>(station).unwrap().0.last(),
        Some(ShipInventoryReport::CreditsChanged {
            current_cr: 10_100,
            cause: CreditChangeCauseType::JobRefresh,
            ..
        })
    ));
    assert!(
        world
            .resource::<JobPostings>()
            .slot(&job.id)
            .unwrap()
            .paid_refresh_requested,
        "an offer refresh marks the slot for a refresh"
    );
    assert!(
        !world.resource::<Jobs>().holds(&job.id),
        "the offer was never accepted"
    );
}

/// Two refresh commands for the same offer the same frame move the fee
/// once: the first marks the slot, so the second reads it as stale and
/// is refused rather than paying again. Input order is accepted either
/// way, since both read the slot fresh and only the first to run finds
/// it unmarked.
#[test]
fn a_second_offer_refresh_the_same_frame_refuses_and_never_double_charges() {
    let mut app = jobs_app();
    let (player, station, job) = offer_fixture(&mut app, 2_000, 10_000);
    post_current(&mut app, &job);

    app.world_mut()
        .write_message(JobOfferRefreshCommand { id: job.id.clone() });
    app.world_mut()
        .write_message(JobOfferRefreshCommand { id: job.id.clone() });
    app.update();

    let world = app.world();
    assert_eq!(world.get::<ShipCredits>(player), Some(&ShipCredits(1_900)));
    assert_eq!(
        world.get::<ShipCredits>(station),
        Some(&ShipCredits(10_100))
    );
    assert_eq!(
        world
            .get::<ShipInventoryReports>(player)
            .unwrap()
            .0
            .iter()
            .filter(|report| matches!(
                report,
                ShipInventoryReport::CreditsChanged {
                    cause: CreditChangeCauseType::JobRefresh,
                    ..
                }
            ))
            .count(),
        1,
        "only the first command's fee is reported"
    );
    assert_eq!(
        world
            .get::<ShipInventoryReports>(station)
            .unwrap()
            .0
            .iter()
            .filter(|report| matches!(
                report,
                ShipInventoryReport::CreditsChanged {
                    cause: CreditChangeCauseType::JobRefresh,
                    ..
                }
            ))
            .count(),
        1,
        "only the first command's fee is reported"
    );
}

/// An offer refresh refuses, moving no credit, both when its slot never
/// posted that id (stale, since `JobPostings::slot` reads nothing
/// current) and when the balance is short of the fee.
#[test]
fn an_offer_refresh_refuses_when_stale_or_short_of_the_fee() {
    let mut app = jobs_app();
    let (player, station, job) = offer_fixture(&mut app, 2_000, 10_000);

    app.world_mut()
        .write_message(JobOfferRefreshCommand { id: job.id.clone() });
    app.update();
    {
        let world = app.world();
        assert_eq!(world.get::<ShipCredits>(player), Some(&ShipCredits(2_000)));
        assert_eq!(
            world.get::<ShipCredits>(station),
            Some(&ShipCredits(10_000))
        );
    }
    assert_eq!(
        take_cues(&mut app),
        [UiSfx::EditorDeny],
        "a stale refresh buzzes"
    );

    let mut app = jobs_app();
    let (player, station, job) = offer_fixture(&mut app, 99, 10_000);
    post_current(&mut app, &job);

    app.world_mut()
        .write_message(JobOfferRefreshCommand { id: job.id.clone() });
    app.update();
    let world = app.world();
    assert_eq!(world.get::<ShipCredits>(player), Some(&ShipCredits(99)));
    assert_eq!(
        world.get::<ShipCredits>(station),
        Some(&ShipCredits(10_000))
    );
    assert_eq!(
        take_cues(&mut app),
        [UiSfx::EditorDeny],
        "a short refresh buzzes"
    );
}

/// A held drop is free wherever it is docked, including at the job's
/// own issuing station: only a board offer's refresh carries a fee.
#[test]
fn a_held_drop_is_free_even_docked_at_the_issuing_station() {
    let mut app = jobs_app();
    let (player, station, job) = drop_fixture(&mut app, 2_000, 10_000, true);
    let station = station.expect("drop_fixture docks when asked");

    app.world_mut()
        .write_message(JobDropCommand { id: job.id.clone() });
    app.update();

    let world = app.world();
    assert_eq!(world.get::<ShipCredits>(player), Some(&ShipCredits(2_000)));
    assert_eq!(
        world.get::<ShipCredits>(station),
        Some(&ShipCredits(10_000))
    );
    let jobs = world.resource::<Jobs>();
    assert!(jobs.is_dropped(&job.id) && !jobs.holds(&job.id));
}

/// The pane raises one `JobHandedIn` for a paid hand-in and one
/// `JobDropped` with the cause `Abandoned` for a confirmed drop, each
/// with the whole job; a drop of the job again, no longer held, raises
/// none.
#[test]
fn a_hand_in_and_a_drop_each_raise_their_job_event_once() {
    #[derive(Resource, Default)]
    struct Raised {
        handed_in: Vec<Job>,
        dropped: Vec<(Job, JobDropCauseType)>,
    }
    fn hear(app: &mut App) {
        app.init_resource::<Raised>();
        app.add_observer(|handed_in: On<JobHandedIn>, mut raised: ResMut<Raised>| {
            raised.handed_in.push(handed_in.job.clone());
        });
        app.add_observer(|dropped: On<JobDropped>, mut raised: ResMut<Raised>| {
            raised.dropped.push((dropped.job.clone(), dropped.cause));
        });
    }

    let mut app = jobs_app();
    hear(&mut app);
    let (_, procure) = hand_in_fixture(&mut app, neutral_civilization());
    app.world_mut().write_message(JobHandInCommand {
        id: procure.id.clone(),
    });
    app.update();
    let raised = app.world().resource::<Raised>();
    assert_eq!(raised.handed_in, [procure]);
    assert!(raised.dropped.is_empty());

    let mut app = jobs_app();
    hear(&mut app);
    let (_, _, distress) = drop_fixture(&mut app, 2_000, 10_000, false);
    for _ in 0..2 {
        app.world_mut().write_message(JobDropCommand {
            id: distress.id.clone(),
        });
        app.update();
    }
    let raised = app.world().resource::<Raised>();
    assert_eq!(raised.dropped, [(distress, JobDropCauseType::Abandoned)]);
    assert!(raised.handed_in.is_empty());
}

/// A scenario's job on the docked station's board has no window: the
/// accept goes through long after any offer would have expired. The
/// accept and the hand-in each raise their job event with the job, whose
/// id carries the key.
#[test]
fn a_scenario_s_job_is_accepted_past_any_window_and_handed_in_under_its_key() {
    #[derive(Resource, Default)]
    struct Raised(Vec<(&'static str, Job)>);

    let mut app = jobs_app();
    app.init_resource::<Raised>();
    app.add_observer(|accepted: On<JobAccepted>, mut raised: ResMut<Raised>| {
        raised.0.push(("accepted", accepted.job.clone()));
    });
    app.add_observer(|handed_in: On<JobHandedIn>, mut raised: ResMut<Raised>| {
        raised.0.push(("handed in", handed_in.job.clone()));
    });
    let (_, slot_job) = hand_in_fixture(&mut app, neutral_civilization());
    let station_id = slot_job.id.poster.clone();
    let job = Job {
        job_id: None,
        item_ask_cr: 0,
        target_sections: 0,
        id: JobId::scenario(station_id.clone(), "walk"),
        kind: JobType::Delivery {
            item: ItemDesignId::from("base/IronOre"),
            count: 4,
        },
        target: station_id,
        leg_m: 0,
        threat: 0,
        reward: JobReward::flat(90),
    };
    let world = app.world_mut();
    world
        .resource_mut::<JobPostings>()
        .post_scenario(job.clone(), 0.0);
    let mut boards = world.query::<&mut JobBoard>();
    boards
        .single_mut(world)
        .expect("the fixture spawns one station")
        .0
        .push(job.clone());
    world.resource_mut::<WorldClock>().play_seconds = 1.0e6;

    app.world_mut()
        .write_message(JobAcceptCommand { id: job.id.clone() });
    app.update();
    assert!(
        app.world().resource::<Jobs>().holds(&job.id),
        "the accept holds the job"
    );
    app.world_mut()
        .write_message(JobHandInCommand { id: job.id.clone() });
    app.update();
    assert!(app.world().resource::<Jobs>().is_completed(&job.id));
    assert_eq!(
        app.world().resource::<Raised>().0,
        [("accepted", job.clone()), ("handed in", job)]
    );
}

/// The accept command plans with the hull gate the pane greys a row by:
/// a procurement whose stack outweighs the hold is refused, holds
/// nothing and raises no accept.
#[test]
fn an_accept_command_for_a_job_the_hull_cannot_do_is_refused() {
    #[derive(Resource, Default)]
    struct Accepted(u32);
    let mut app = jobs_app();
    app.init_resource::<Accepted>();
    app.add_observer(|_: On<JobAccepted>, mut accepted: ResMut<Accepted>| accepted.0 += 1);
    let (_, slot_job) = hand_in_fixture(&mut app, neutral_civilization());
    let station_id = slot_job.id.poster.clone();
    let iron = ItemDesignId::from("base/IronOre");
    // The fixture's hold takes 100 kg.
    let one_g = test_items().design(&iron).stack_mass_g(1);
    let count = u32::try_from(100_000 / one_g + 1).expect("a small count");
    let job = Job {
        job_id: None,
        item_ask_cr: 0,
        target_sections: 0,
        id: JobId::scenario(station_id.clone(), "heavy"),
        kind: JobType::Delivery { item: iron, count },
        target: station_id,
        leg_m: 0,
        threat: 0,
        reward: JobReward::flat(90),
    };
    let world = app.world_mut();
    world
        .resource_mut::<JobPostings>()
        .post_scenario(job.clone(), 0.0);
    let mut boards = world.query::<&mut JobBoard>();
    boards
        .single_mut(world)
        .expect("the fixture spawns one station")
        .0
        .push(job.clone());
    take_cues(&mut app);

    app.world_mut()
        .write_message(JobAcceptCommand { id: job.id.clone() });
    app.update();
    assert!(
        !app.world().resource::<Jobs>().holds(&job.id),
        "the hold cannot take the stack, so the board refuses the accept"
    );
    assert_eq!(app.world().resource::<Accepted>().0, 0);
    assert_eq!(take_cues(&mut app), [UiSfx::EditorDeny]);
}

/// The hand-in that takes a civilization's third merit raises one
/// `RelationChanged` with its step up.
#[test]
fn a_hand_in_that_steps_a_relation_raises_one_relation_changed() {
    #[derive(Resource, Default)]
    struct RelationSteps(Vec<RelationStep>);

    let civilization = neutral_civilization();
    let mut app = jobs_app();
    app.init_resource::<RelationSteps>();
    app.add_observer(
        |changed: On<RelationChanged>, mut steps: ResMut<RelationSteps>| {
            steps.0.push(changed.0);
        },
    );
    let (_, job) = hand_in_fixture(&mut app, civilization);

    app.world_mut()
        .write_message(JobHandInCommand { id: job.id });
    app.update();
    app.update();
    assert_eq!(
        app.world().resource::<RelationSteps>().0,
        [RelationStep {
            civilization,
            from: RelationType::Neutral,
            to: RelationType::Ally,
        }]
    );
}

#[test]
fn a_board_disables_the_accept_of_a_job_the_hull_cannot_do_and_tags_a_gone_target_with_why() {
    assert_eq!(
        board_listing(Err(BoardAcceptRefusalType::Hull(
            JobHullRefusalType::NoWeapon
        ))),
        (VerbGate::Disabled, "Needs a weapon section".to_string()),
        "the hover names the part the hull lacks"
    );
    assert_eq!(
        board_listing(Err(BoardAcceptRefusalType::Accept(
            JobAcceptRefusalType::TargetGone
        ))),
        (VerbGate::Tagged("GONE"), "The target is gone".to_string()),
        "a fit job with a gone target is listed tagged"
    );
    assert_eq!(
        board_listing(Ok(())),
        (VerbGate::Ready, String::new()),
        "a fit, open job lists with Accept and no hover"
    );
}

#[test]
fn a_leg_reads_in_kilometres_to_one_decimal_and_a_job_without_one_reads_nothing() {
    assert_eq!(range_text(0), "");
    assert_eq!(range_text(12_000), "12 km");
    assert_eq!(range_text(4_200), "4.2 km");
    assert_eq!(range_text(9_940), "9.9 km");
    assert_eq!(range_text(9_960), "10 km", "rounds to the tenth");
    assert_eq!(range_text(33_440), "33 km", "whole kilometres from 10 km");
    assert_eq!(range_text(u32::MAX), "4294967 km");
}

/// A hail accept or decline the director took clicks once; an answer it
/// refused buzzes once; a hand-in it took plays no pane cue and starts
/// the balance count-up.
#[test]
fn a_taken_hail_answer_clicks_a_refused_one_buzzes_and_a_hand_in_counts_up() {
    let mut app = jobs_app();
    app.add_message::<HailAnswered>();
    app.add_systems(Update, cue_hail_answers.before(play_jobs_cue));
    app.world_mut().write_message(HailAnswered {
        answer: HailAnswerType::Decline,
        taken: true,
    });
    app.update();
    assert_eq!(take_cues(&mut app), [UiSfx::MenuSelect]);
    app.world_mut().write_message(HailAnswered {
        answer: HailAnswerType::Accept,
        taken: false,
    });
    app.update();
    assert_eq!(take_cues(&mut app), [UiSfx::EditorDeny]);
    app.update();
    assert!(take_cues(&mut app).is_empty(), "each cue plays once");

    app.world_mut().write_message(HailAnswered {
        answer: HailAnswerType::HandIn,
        taken: false,
    });
    app.update();
    assert_eq!(take_cues(&mut app), [UiSfx::EditorDeny]);
    assert_eq!(
        *app.world().resource::<BalanceCountUp>(),
        BalanceCountUp::default()
    );
    app.world_mut().write_message(HailAnswered {
        answer: HailAnswerType::HandIn,
        taken: true,
    });
    app.update();
    assert!(
        take_cues(&mut app).is_empty(),
        "the paid line on the HUD plays the payout sound"
    );
    assert_ne!(
        *app.world().resource::<BalanceCountUp>(),
        BalanceCountUp::default(),
        "the pane head counts the reward up"
    );
}

/// The pane over a live world: [`update_jobs_pane`] fills the page
/// [`jobs_body`] spawns, with no layout.
fn pane_app() -> App {
    let mut app = jobs_app();
    fit_jobs_pane(&mut app);
    app.world_mut()
        .commands()
        .spawn(Node::default())
        .with_children(jobs_body);
    app.world_mut().flush();
    app
}

/// Add the pane's view system and all it reads to `app`.
fn fit_jobs_pane(app: &mut App) {
    app.insert_resource(InterfaceIcons::blank());
    app.init_resource::<GoalProgress>();
    app.init_resource::<GoalRecord>();
    app.init_resource::<Encounters>();
    app.add_message::<HailAnswerCommand>();
    app.add_systems(
        Update,
        update_jobs_pane
            .run_if(no_button_held)
            .after(apply_job_commands),
    );
}

/// Activate the button or row named `name`, as a click or a key does.
fn pane_press(app: &mut App, name: &str) {
    let world = app.world_mut();
    let entity = world
        .query::<(Entity, &Name)>()
        .iter(world)
        .find(|(_, each)| each.as_str() == name)
        .map(|(entity, _)| entity)
        .unwrap_or_else(|| panic!("the pane draws {name}"));
    world.trigger(Activate { entity });
    world.flush();
    app.update();
}

/// Whether the pane draws a node named `name`.
fn pane_has(app: &mut App, name: &str) -> bool {
    let world = app.world_mut();
    world
        .query::<&Name>()
        .iter(world)
        .any(|each| each.as_str() == name)
}

/// A player hull with a docking section, a hold and 2,000 cr, free in
/// space.
fn pane_player(app: &mut App) -> Entity {
    let player = app
        .world_mut()
        .spawn((
            SpaceshipRootMarker,
            PlayerSpaceshipMarker,
            ShipDesignSections::default(),
            ShipCredits(2_000),
            ShipInventoryReports::default(),
            ShipInventory::new(&test_items(), 100_000, []),
            GlobalTransform::default(),
        ))
        .id();
    app.world_mut()
        .spawn((SectionMarker, DockingSectionMarker, ChildOf(player)));
    player
}

/// A living station that posts one procurement, current in its slot 0.
fn pane_station(app: &mut App) -> Entity {
    let station_id = GeneratedBodyId::new(SectorCoord::ORIGIN, "cluster_0_0_0_station", 0);
    let job = Job {
        job_id: None,
        item_ask_cr: 0,
        target_sections: 0,
        id: JobId::slot(station_id.clone(), 0, 0),
        kind: JobType::Delivery {
            item: ItemDesignId::from("base/IronOre"),
            count: 4,
        },
        target: station_id.clone(),
        leg_m: 0,
        threat: 0,
        reward: JobReward::flat(146),
    };
    post_current(app, &job);
    app.world_mut()
        .spawn((
            StationMarker,
            station_id,
            StationBuilds(Vec::new()),
            JobBoard(vec![job]),
            ShipCredits(10_000),
            ShipInventoryReports::default(),
        ))
        .id()
}

/// Hold the player's clamp on `partner`, in place of any earlier one.
fn pane_dock(app: &mut App, player: Entity, partner: Entity) {
    let connection = app
        .world_mut()
        .spawn(DockingConnection {
            first_ship: player,
            first_section: Entity::PLACEHOLDER,
            second_ship: partner,
            second_section: Entity::PLACEHOLDER,
            helm: DockedHelmType::Neutral,
            measurement_fault: false,
        })
        .id();
    app.world_mut().entity_mut(player).insert(DockedShip {
        connection,
        helm: Quat::IDENTITY,
        drives: false,
    });
}

/// A record with a hail of `kind` live and its offer standing, and the
/// offered job.
fn pane_hail(kind: HailJobType) -> (Encounters, Job) {
    let caller = GeneratedBodyId::new(SectorCoord::ORIGIN, "encounter_0_caller", 0);
    let job = plan_hail_offer(42, kind, &caller, 0, 6_000, 0.5, &test_items())
        .expect("the test items hold an item a supply job asks for");
    let record = Encounters {
        fired: 1,
        travel_seconds: 0.0,
        offer: Some(EncounterOffer {
            job: job.clone(),
            expires_at: HAIL_OFFER_SECONDS,
        }),
        live: Some(EncounterLive {
            design: "test/hail".into(),
            name: "Vel civilian".to_string(),
            bodies: vec![caller],
            started_at: 0.0,
        }),
        retry_seconds: 0.0,
        look_seconds: 0.0,
    };
    (record, job)
}

/// The `Name`s of the job rows under the panel named `panel`, in order.
fn pane_rows(app: &mut App, panel: &str) -> Vec<String> {
    let world = app.world_mut();
    let root = world
        .query::<(Entity, &Name)>()
        .iter(world)
        .find(|(_, name)| name.as_str() == panel)
        .map(|(entity, _)| entity)
        .unwrap_or_else(|| panic!("the pane draws {panel}"));
    let mut rows = Vec::new();
    let mut open = vec![root];
    while let Some(node) = open.pop() {
        if world.get::<JobRow>(node).is_some() {
            rows.push(world.get::<Name>(node).expect("a row is named").to_string());
        }
        if let Some(children) = world.get::<Children>(node) {
            open.extend(children.iter().rev());
        }
    }
    rows
}

/// The gate on the verb named `name`.
fn pane_gate(app: &mut App, name: &str) -> VerbGate {
    let world = app.world_mut();
    world
        .query::<(&Name, &VerbGate)>()
        .iter(world)
        .find(|(each, _)| each.as_str() == name)
        .map(|(_, gate)| gate.clone())
        .unwrap_or_else(|| panic!("the pane draws the verb {name}"))
}

#[test]
fn a_standing_offer_is_an_available_row_and_a_held_row_only_once_accepted() {
    let mut app = pane_app();
    pane_player(&mut app);
    let (record, job) = pane_hail(HailJobType::Distress);
    let job_id = job.id.clone();
    app.insert_resource(record);
    app.update();
    assert_eq!(pane_rows(&mut app, JOBS_AVAILABLE), ["JobsAvailableRow-0"]);
    assert!(pane_rows(&mut app, JOBS_ASSIGNED).is_empty());
    assert_eq!(
        pane_gate(&mut app, &format!("{JOB_ACCEPT_PREFIX}0")),
        VerbGate::Ready,
        "the row's Accept works with no dock"
    );
    pane_press(&mut app, &format!("{JOBS_AVAILABLE_ROW_PREFIX}0"));

    // What the director does with the accept, by the press or the dock.
    app.world_mut().resource_mut::<Encounters>().offer = None;
    app.world_mut().resource_mut::<Jobs>().accept(job);
    app.update();
    assert!(pane_rows(&mut app, JOBS_AVAILABLE).is_empty());
    assert_eq!(pane_rows(&mut app, JOBS_ASSIGNED), ["JobsAssignedRow-0"]);
    assert_eq!(
        app.world().resource::<JobsRuntime>().picked,
        Some(JobsPickType::Job(job_id)),
        "the pick follows the job from Available to Assigned"
    );
    assert!(
        !pane_has(&mut app, &format!("{JOB_HAND_IN_PREFIX}0")),
        "away from its caller, no claim"
    );
}

#[test]
fn a_held_hail_job_shows_hand_in_only_while_docked_with_its_caller() {
    let mut app = pane_app();
    let player = pane_player(&mut app);
    let station = pane_station(&mut app);
    let (mut record, job) = pane_hail(HailJobType::Supply);
    let JobType::Supply { item, count, .. } = job.kind.clone() else {
        panic!("a supply hail offers a supply job, not {:?}", job.kind);
    };
    record.offer = None;
    app.insert_resource(record);
    app.world_mut().resource_mut::<Jobs>().accept(job.clone());
    let caller = app
        .world_mut()
        .spawn((job.id.poster.clone(), GlobalTransform::default()))
        .id();
    let hand_in = format!("{JOB_HAND_IN_PREFIX}0");
    app.update();
    assert!(!pane_has(&mut app, &hand_in), "in space");

    pane_dock(&mut app, player, station);
    app.update();
    assert!(
        !pane_has(&mut app, &hand_in),
        "no station hands a hail job in"
    );

    pane_dock(&mut app, player, caller);
    app.update();
    assert!(!pane_has(&mut app, &hand_in), "the hold is short");

    app.world_mut()
        .get_mut::<ShipInventory>(player)
        .unwrap()
        .add(&test_items(), &item, count);
    app.update();
    assert!(
        pane_has(&mut app, &hand_in),
        "docked with the goods: the claim"
    );

    let world = app.world_mut();
    let button = world
        .query::<(Entity, &Name)>()
        .iter(world)
        .find(|(_, name)| name.as_str() == hand_in)
        .map(|(entity, _)| entity)
        .expect("the held row shows Hand in");
    world.trigger(Activate { entity: button });
    world.flush();
    let answers: Vec<HailAnswerCommand> = world
        .resource_mut::<Messages<HailAnswerCommand>>()
        .drain()
        .collect();
    assert_eq!(
        answers,
        [HailAnswerCommand {
            answer: HailAnswerType::HandIn
        }]
    );
    assert!(
        world.resource::<Messages<JobHandInCommand>>().is_empty(),
        "a hail job is not handed in at a station"
    );
}

/// The goal step hand-ins a test heard, in order.
#[derive(Resource, Default)]
struct HeardHandIns(Vec<GoalStepHandedIn>);

/// The jobs app with a two-step goal, step 1 met, an undocked player
/// with 2,000 cr and the clock at 120 s.
fn goal_app() -> (App, Entity) {
    let mut app = jobs_app();
    app.insert_resource(GoalProgress {
        role: "Bounty hunter".to_string(),
        title: "A kill list".to_string(),
        steps: vec![
            GoalStep {
                id: "bounties".into(),
                line: GoalLine::new("Bounties handed in", 3, 3),
                reward_cr: 3_000,
            },
            GoalStep {
                id: "station".into(),
                line: GoalLine::new("Stations owned", 0, 1),
                reward_cr: 10_000,
            },
        ],
    });
    app.init_resource::<GoalRecord>();
    app.add_message::<GoalHandInCommand>();
    app.add_systems(Update, apply_goal_hand_ins.before(play_jobs_cue));
    app.init_resource::<HeardHandIns>();
    app.add_observer(
        |handed: On<GoalStepHandedIn>, mut heard: ResMut<HeardHandIns>| {
            heard.0.push(*handed);
        },
    );
    app.world_mut().resource_mut::<WorldClock>().play_seconds = 120.0;
    let player = app
        .world_mut()
        .spawn((
            SpaceshipRootMarker,
            PlayerSpaceshipMarker,
            ShipCredits(2_000),
            ShipInventoryReports::default(),
        ))
        .id();
    (app, player)
}

/// Undocked, the current met step's Hand in pays its reward with cause
/// `GoalReward`, stamps the step at the clock, raises one
/// `GoalStepHandedIn` and plays the payout cue; a later step, the paid
/// step again and a step past the chain each pay nothing and buzz.
#[test]
fn the_goal_hand_in_pays_from_anywhere_with_cause_goal_reward_and_the_payout_cue() {
    let (mut app, player) = goal_app();
    assert!(app.world().get::<DockedShip>(player).is_none());

    app.world_mut().write_message(GoalHandInCommand { step: 1 });
    app.update();
    assert_eq!(
        app.world().get::<ShipCredits>(player),
        Some(&ShipCredits(2_000))
    );
    assert!(app.world().resource::<GoalRecord>().paid.is_empty());
    assert_eq!(
        take_cues(&mut app),
        [UiSfx::EditorDeny],
        "a later step buzzes"
    );

    app.world_mut().write_message(GoalHandInCommand { step: 0 });
    app.update();
    assert_eq!(
        app.world().get::<ShipCredits>(player),
        Some(&ShipCredits(5_000))
    );
    assert_eq!(
        app.world()
            .get::<ShipInventoryReports>(player)
            .map(|reports| &reports.0[..]),
        Some(
            &[ShipInventoryReport::CreditsChanged {
                previous_cr: 2_000,
                current_cr: 5_000,
                cause: CreditChangeCauseType::GoalReward,
            }][..]
        ),
        "the reward is one credit change, caused by the goal"
    );
    assert_eq!(
        app.world().resource::<GoalRecord>().paid,
        vec![GoalPaidStep {
            step: "bounties".into(),
            at: 120.0
        }]
    );
    assert_eq!(
        app.world().resource::<HeardHandIns>().0,
        vec![GoalStepHandedIn {
            step: 0,
            reward_cr: 3_000
        }]
    );
    assert_eq!(
        take_cues(&mut app),
        [UiSfx::Payout],
        "one payout cue, no click"
    );

    for step in [0, 5] {
        app.world_mut().write_message(GoalHandInCommand { step });
        app.update();
        assert_eq!(
            take_cues(&mut app),
            [UiSfx::EditorDeny],
            "step {step} buzzes"
        );
    }
    assert_eq!(
        app.world().get::<ShipCredits>(player),
        Some(&ShipCredits(5_000))
    );
    assert_eq!(
        app.world().resource::<GoalRecord>().paid,
        vec![GoalPaidStep {
            step: "bounties".into(),
            at: 120.0
        }]
    );
    assert_eq!(app.world().resource::<HeardHandIns>().0.len(), 1);
}

/// The Goal section lists every step in chain order under the goal's title:
/// a paid step with how long ago it was paid, the current step ready once
/// met and not while short, a later step after it.
#[test]
fn the_goal_section_reads_paid_current_and_later_steps() {
    let progress = |stations: u64| GoalProgress {
        role: "Bounty hunter".to_string(),
        title: "A kill list".to_string(),
        steps: vec![
            GoalStep {
                id: "bounties".into(),
                line: GoalLine::new("Bounties handed in", 3, 3),
                reward_cr: 3_000,
            },
            GoalStep {
                id: "station".into(),
                line: GoalLine::new("Stations owned", stations, 1),
                reward_cr: 10_000,
            },
        ],
    };
    let record = |paid_at: Vec<f64>| GoalRecord {
        paid: ["bounties", "station"]
            .into_iter()
            .zip(paid_at)
            .map(|(step, at)| GoalPaidStep {
                step: step.into(),
                at,
            })
            .collect(),
        hulls_taken: 0,
    };
    let view = |progress: &GoalProgress, record: &GoalRecord| {
        let objectives = open_objectives(
            &Chart::default(),
            &Jobs::default(),
            None,
            None,
            progress,
            record,
        );
        GoalView::of(progress, record, &objectives, 0, 3_720.0).expect("a goal section")
    };
    let states = |view: &GoalView| {
        view.steps
            .iter()
            .map(|step| step.state.clone())
            .collect::<Vec<_>>()
    };

    let fresh = view(&progress(0), &record(Vec::new()));
    assert_eq!(
        states(&fresh),
        [
            GoalStepStateType::Current {
                hand_in: HandInSlotType::Claim
            },
            GoalStepStateType::Later
        ]
    );
    assert_eq!(fresh.title, "A kill list");
    assert_eq!(fresh.steps[1].code, "GOAL-2");
    assert!(
        fresh.steps.iter().all(|step| step.ago.is_none()),
        "a step not paid has no paid time"
    );

    let one = view(&progress(0), &record(vec![60.0]));
    assert_eq!(
        states(&one),
        [
            GoalStepStateType::Paid(60.0),
            GoalStepStateType::Current {
                hand_in: HandInSlotType::Empty
            }
        ]
    );

    let met = view(&progress(1), &record(vec![60.0, 90.0]));
    assert_eq!(
        states(&met),
        [GoalStepStateType::Paid(60.0), GoalStepStateType::Paid(90.0)]
    );
    assert_eq!(
        met.steps
            .iter()
            .map(|step| step.ago.as_deref())
            .collect::<Vec<_>>(),
        [Some("1 h ago"), Some("1 h ago")],
        "a paid step reads how long ago it was paid"
    );
    assert_eq!(
        GoalView::of(&GoalProgress::default(), &record(Vec::new()), &[], 0, 0.0),
        None,
        "no goal, no block"
    );
}

/// No row is picked until one is pressed; a row press picks its job and
/// paints only that row lit. Every row keeps its verbs whatever the pick.
#[test]
fn a_row_press_picks_its_job_and_lights_only_its_row() {
    let mut app = pane_app();
    pane_player(&mut app);
    let (record, _) = pane_hail(HailJobType::Distress);
    let (_, held) = pane_hail(HailJobType::Supply);
    let held = Job {
        job_id: None,
        item_ask_cr: 0,
        target_sections: 0,
        id: JobId::slot(held.id.poster.clone(), 7, 0),
        ..held
    };
    app.insert_resource(record);
    app.world_mut().resource_mut::<Jobs>().accept(held.clone());
    app.update();
    let available = format!("{JOBS_AVAILABLE_ROW_PREFIX}0");
    let assigned = format!("{JOBS_ASSIGNED_ROW_PREFIX}0");
    assert_eq!(
        app.world().resource::<JobsRuntime>().picked,
        None,
        "no row is picked for the player"
    );
    let accept = format!("{JOB_ACCEPT_PREFIX}0");
    let drop = format!("{JOB_DROP_PREFIX}0");
    let hand_in_at = format!("{JOB_HAND_IN_AT_PREFIX}0");
    assert!(pane_has(&mut app, &accept) && pane_has(&mut app, &drop));
    assert!(
        pane_has(&mut app, &hand_in_at),
        "away from its hand-in, the held row ends in its station"
    );
    assert_eq!(hand_ins_under(&mut app, &available), 0, "an offer has none");

    pane_press(&mut app, &assigned);
    app.update();
    assert_eq!(
        app.world().resource::<JobsRuntime>().picked,
        Some(JobsPickType::Job(held.id.clone()))
    );
    let world = app.world_mut();
    let lit: Vec<String> = world
        .query_filtered::<&Name, (With<JobRow>, With<Selected>)>()
        .iter(world)
        .map(ToString::to_string)
        .collect();
    assert_eq!(lit, [assigned.as_str()], "only the picked row is lit");
    assert!(pane_has(&mut app, &accept) && pane_has(&mut app, &drop));
    assert!(pane_has(&mut app, &hand_in_at), "the pick moves no verb");
    assert!(pane_has(&mut app, &available), "a pick filters no row out");
}

/// The icon buttons under the node named `name`, left to right.
fn verbs_under(app: &mut App, name: &str) -> Vec<String> {
    let world = app.world_mut();
    let mut open = vec![world
        .query::<(Entity, &Name)>()
        .iter(world)
        .find(|(_, each)| each.as_str() == name)
        .map(|(entity, _)| entity)
        .unwrap_or_else(|| panic!("the pane draws {name}"))];
    let mut verbs = Vec::new();
    while let Some(node) = open.pop() {
        if world.get::<IconButtonType>(node).is_some() {
            verbs.push(
                world
                    .get::<Name>(node)
                    .expect("a verb is named")
                    .to_string(),
            );
        }
        if let Some(children) = world.get::<Children>(node) {
            open.extend(children.iter().rev());
        }
    }
    verbs
}

/// A row's Drop only asks, however often it is pressed before the ask
/// draws, and Back only cancels the ask: the job stays held. Confirm, in
/// Drop's place, drops it with no payout.
#[test]
fn only_confirm_after_drop_drops_a_held_job_and_back_keeps_it() {
    let mut app = pane_app();
    let (player, _, job) = drop_fixture(&mut app, 2_000, 0, false);
    app.update();
    let drop = format!("{JOB_DROP_PREFIX}0");
    let kept = |app: &App| {
        app.world().resource::<Jobs>().holds(&job.id)
            && app.world().get::<ShipCredits>(player) == Some(&ShipCredits(2_000))
    };
    assert!(!pane_has(&mut app, JOB_ASK_CONFIRM));

    let row = format!("{JOBS_ASSIGNED_ROW_PREFIX}0");
    let map = format!("{JOB_MAP_PREFIX}0");
    let hand_in_at = format!("{JOB_HAND_IN_AT_PREFIX}0");
    assert_eq!(
        verbs_under(&mut app, &row),
        [map.as_str(), hand_in_at.as_str(), drop.as_str()]
    );

    let world = app.world_mut();
    let entity = world
        .query::<(Entity, &Name)>()
        .iter(world)
        .find(|(_, name)| name.as_str() == drop)
        .map(|(entity, _)| entity)
        .expect("the row draws its Drop");
    world.trigger(Activate { entity });
    pane_press(&mut app, &drop);
    app.update();
    assert!(kept(&app), "Drop keeps the job and the balance");
    assert_eq!(
        verbs_under(&mut app, &row),
        [map.as_str(), JOB_ASK_BACK, JOB_ASK_CONFIRM],
        "Drop asks: Back in the verb's place, Confirm in Drop's"
    );
    assert_eq!(pane_hint(&mut app, JOB_ASK_CONFIRM), "Discard");

    pane_press(&mut app, JOB_ASK_BACK);
    app.update();
    assert!(kept(&app), "Back keeps the job and the balance");
    assert!(pane_has(&mut app, &drop) && !pane_has(&mut app, JOB_ASK_CONFIRM));

    pane_press(&mut app, &drop);
    app.update();
    pane_press(&mut app, JOB_ASK_CONFIRM);
    let jobs = app.world().resource::<Jobs>();
    assert!(jobs.is_dropped(&job.id) && !jobs.holds(&job.id));
    assert!(!jobs.is_completed(&job.id), "a drop is no hand-in");
    assert_eq!(
        app.world().get::<ShipCredits>(player),
        Some(&ShipCredits(2_000)),
        "a drop pays nothing"
    );
}

/// The tooltip on the verb named `name`.
fn pane_hint(app: &mut App, name: &str) -> String {
    let world = app.world_mut();
    world
        .query::<(&Name, &Tooltip)>()
        .iter(world)
        .find(|(each, _)| each.as_str() == name)
        .map(|(_, hint)| hint.0.clone())
        .unwrap_or_else(|| panic!("the pane draws the verb {name} with a hover"))
}

/// A disabled offer row's Accept hover reads its refusal and its paid
/// Drop's the fee: here the hull lacks the docking section a distress call
/// asks for, and the balance is short of the fee. A held job's Drop and the
/// hail offer's Decline are free: their hover reads no price.
#[test]
fn a_disabled_row_icon_hover_reads_its_refusal_or_its_credits() {
    let mut app = pane_app();
    let (_, station, job) = offer_fixture(&mut app, 50, 0);
    app.world_mut()
        .entity_mut(station)
        .insert(JobBoard(vec![job.clone()]));
    post_current(&mut app, &job);
    app.update();
    let accept = format!("{JOB_ACCEPT_PREFIX}0");
    let refresh = format!("{JOB_REFRESH_PREFIX}0");
    assert_eq!(pane_gate(&mut app, &accept), VerbGate::Disabled);
    assert_eq!(pane_hint(&mut app, &accept), "Needs a docking section");
    assert_eq!(pane_gate(&mut app, &refresh), VerbGate::Disabled);
    assert_eq!(pane_hint(&mut app, &refresh), "Discard 100 cr");

    let mut app = pane_app();
    let (record, _) = pane_hail(HailJobType::Distress);
    app.insert_resource(record);
    drop_fixture(&mut app, 2_000, 0, false);
    app.update();
    assert_eq!(pane_hint(&mut app, JOB_HAIL_DECLINE), "Discard");
    assert_eq!(
        pane_hint(&mut app, &format!("{JOB_DROP_PREFIX}0")),
        "Discard"
    );
}

#[test]
fn a_paid_time_reads_whole_minutes_from_one_then_whole_hours() {
    assert_eq!(ago_text(0.0), "1 min ago");
    assert_eq!(ago_text(59.0), "1 min ago");
    assert_eq!(ago_text(150.0), "2 min ago");
    assert_eq!(ago_text(3_599.0), "59 min ago");
    assert_eq!(ago_text(3_600.0), "1 h ago");
    assert_eq!(ago_text(9_000.0), "2 h ago");
    assert_eq!(
        ago_text(-5.0),
        "1 min ago",
        "a clock step back reads the floor"
    );
}

/// How many Hand in buttons, a job's or a goal step's, stand under the
/// node named `name`.
fn hand_ins_under(app: &mut App, name: &str) -> usize {
    let world = app.world_mut();
    let root = world
        .query::<(Entity, &Name)>()
        .iter(world)
        .find(|(_, each)| each.as_str() == name)
        .map(|(entity, _)| entity)
        .unwrap_or_else(|| panic!("the pane draws {name}"));
    let mut count = 0;
    let mut open = vec![root];
    while let Some(node) = open.pop() {
        let held = world
            .get::<JobActionButton>(node)
            .is_some_and(|button| matches!(button.list, JobListType::Held | JobListType::HailHeld));
        if held || world.get::<GoalHandInButton>(node).is_some() {
            count += 1;
        }
        if let Some(children) = world.get::<Children>(node) {
            open.extend(children.iter());
        }
    }
    count
}

/// The hover of the node named `name`.
fn pane_tooltip(app: &mut App, name: &str) -> String {
    let world = app.world_mut();
    world
        .query::<(&Name, &Tooltip)>()
        .iter(world)
        .find(|(each, _)| each.as_str() == name)
        .map(|(_, tooltip)| tooltip.0.clone())
        .unwrap_or_else(|| panic!("the pane draws {name} with a hover"))
}

/// The `StateChip` words under the node named `name`.
fn chips_under(app: &mut App, name: &str) -> Vec<String> {
    let world = app.world_mut();
    let root = world
        .query::<(Entity, &Name)>()
        .iter(world)
        .find(|(_, each)| each.as_str() == name)
        .map(|(entity, _)| entity)
        .unwrap_or_else(|| panic!("the pane draws {name}"));
    let mut words = Vec::new();
    let mut open = vec![root];
    while let Some(node) = open.pop() {
        if world.get::<StateChipLabel>(node).is_some() {
            if let Some(text) = world.get::<Text>(node) {
                words.push(text.0.clone());
            }
        }
        if let Some(children) = world.get::<Children>(node) {
            open.extend(children.iter());
        }
    }
    words
}

/// A held distress call reads no `Done` until the dock with its caller
/// marks it done; then its Assigned row reads `Done` in open space, far
/// from where it hands in, and keeps its station mark there.
#[test]
fn a_done_job_reads_done_in_its_row_away_from_its_hand_in() {
    let mut app = pane_app();
    let (_, _, job) = drop_fixture(&mut app, 2_000, 0, false);
    app.update();
    let row = format!("{JOBS_ASSIGNED_ROW_PREFIX}0");
    assert!(chips_under(&mut app, &row).is_empty(), "not done: no chip");

    app.world_mut().resource_mut::<Jobs>().mark_done(&job.id);
    app.update();
    assert_eq!(chips_under(&mut app, &row), ["Done"]);
    assert!(
        !pane_has(&mut app, &format!("{JOB_HAND_IN_PREFIX}0"))
            && pane_has(&mut app, &format!("{JOB_HAND_IN_AT_PREFIX}0")),
        "the claim waits for the dock at its station"
    );
}

/// Docked at the station a distress call hands in at, the job not yet done
/// reads no `Done` and keeps its station mark, not the claim. The caller's
/// dock marks it done: then `Done` and the claim, with no hover. A station
/// with no credits keeps the claim: its balance never refuses a hand-in.
#[test]
fn docked_at_its_hand_in_a_job_reads_done_only_once_its_work_is_done() {
    let mut app = pane_app();
    let (_, station, job) = drop_fixture(&mut app, 2_000, 1_000, true);
    app.update();
    let row = format!("{JOBS_ASSIGNED_ROW_PREFIX}0");
    assert!(chips_under(&mut app, &row).is_empty(), "here, not done");
    let hand_in = format!("{JOB_HAND_IN_PREFIX}0");
    let hand_in_at = format!("{JOB_HAND_IN_AT_PREFIX}0");
    assert!(!pane_has(&mut app, &hand_in));
    assert!(
        pane_tooltip(&mut app, &hand_in_at).starts_with("Hand in at "),
        "{}",
        pane_tooltip(&mut app, &hand_in_at)
    );

    app.world_mut().resource_mut::<Jobs>().mark_done(&job.id);
    app.update();
    assert_eq!(chips_under(&mut app, &row), ["Done"]);
    assert!(pane_has(&mut app, &hand_in) && !pane_has(&mut app, &hand_in_at));
    assert_eq!(pane_tooltip(&mut app, &hand_in), "", "no reward hover");

    let station = station.expect("the fixture docks at the station");
    app.world_mut().get_mut::<ShipCredits>(station).unwrap().0 = 0;
    app.update();
    assert!(pane_has(&mut app, &hand_in) && !pane_has(&mut app, &hand_in_at));
}

/// A held recovery whose units taken off its wreck are all aboard reads
/// `Done` in its row, with no undock: only the hand-in is left. It reads no `Done` again once some leave the hold.
#[test]
fn a_recovery_with_its_stack_aboard_reads_done_until_the_stack_leaves() {
    let mut app = pane_app();
    let station = GeneratedBodyId::new(SectorCoord::ORIGIN, "cluster_0_0_0_station", 0);
    let plate = ItemDesignId::from("base/HullPlate");
    let job = Job {
        job_id: None,
        item_ask_cr: 0,
        target_sections: 0,
        id: JobId::slot(station.clone(), 0, 0),
        kind: JobType::Salvage {
            wreck: GeneratedBodyId::new(SectorCoord::ORIGIN, "job_wreck", 0),
            wreck_name: "Wreck".to_string(),
            item: plate.clone(),
            count: 3,
        },
        target: station,
        leg_m: 0,
        threat: 0,
        reward: JobReward::flat(146),
    };
    let player = app
        .world_mut()
        .spawn((
            SpaceshipRootMarker,
            PlayerSpaceshipMarker,
            ShipDesignSections::default(),
            ShipCredits(0),
            ShipInventory::new(&test_items(), 1_000_000, [(plate.clone(), 3)]),
            ShipInventoryReports::default(),
            // The pane reads the player's hold off its placed hull.
            GlobalTransform::default(),
        ))
        .id();
    {
        let mut jobs = app.world_mut().resource_mut::<Jobs>();
        jobs.accept(job.clone());
        jobs.count_wreck_transfer(&job.id, ItemTransferType::Take, 3);
    }
    app.update();
    let row = format!("{JOBS_ASSIGNED_ROW_PREFIX}0");
    assert_eq!(chips_under(&mut app, &row), ["Done"], "3 / 3 aboard");

    app.world_mut()
        .get_mut::<ShipInventory>(player)
        .expect("the player has a hold")
        .remove(&plate, 1);
    app.update();
    assert!(chips_under(&mut app, &row).is_empty(), "2 / 3 aboard");
}

/// Every text under the node named `name`, in tree order.
fn texts_under(app: &mut App, name: &str) -> Vec<String> {
    let world = app.world_mut();
    let root = world
        .query::<(Entity, &Name)>()
        .iter(world)
        .find(|(_, each)| each.as_str() == name)
        .map(|(entity, _)| entity)
        .unwrap_or_else(|| panic!("the pane draws {name}"));
    let mut texts = Vec::new();
    let mut open = vec![root];
    while let Some(node) = open.pop() {
        if let Some(text) = world.get::<Text>(node) {
            texts.push(text.0.clone());
        }
        if let Some(children) = world.get::<Children>(node) {
            open.extend(children.iter().rev());
        }
    }
    texts
}

/// A held job reads its `JOB-n` in its Assigned row, as the Map and the HUD
/// chip call it. Its Map opens the Sectors view on its body's cell with its
/// row lit; its station mark opens it on where it hands in, lighting no row.
#[test]
fn a_held_job_reads_its_code_and_its_map_opens_its_body_s_cell_with_its_row_lit() {
    let mut app = pane_app();
    app.init_resource::<MapRuntime>();
    app.insert_resource(InterfacePaneType::Jobs);
    let (_, _, job) = drop_fixture(&mut app, 2_000, 0, false);
    app.update();
    let title = job.title(&test_items());
    let row = format!("{JOBS_ASSIGNED_ROW_PREFIX}0");
    assert!(
        texts_under(&mut app, &row).contains(&format!("JOB-1  {title}")),
        "{:?}",
        texts_under(&mut app, &row)
    );

    pane_press(&mut app, &format!("{JOB_MAP_PREFIX}0"));
    let caller = job
        .located_body()
        .expect("a distress call is about its caller");
    let map = app.world().resource::<MapRuntime>();
    assert_eq!(map.chart_show, Some(MapChartMarkType::Cell(caller.origin)));
    assert_eq!(map.chart_job, Some(job.id.clone()));
    assert_eq!(
        *app.world().resource::<InterfacePaneType>(),
        InterfacePaneType::Map
    );

    *app.world_mut().resource_mut::<InterfacePaneType>() = InterfacePaneType::Jobs;
    pane_press(&mut app, &format!("{JOB_HAND_IN_AT_PREFIX}0"));
    let map = app.world().resource::<MapRuntime>();
    assert_eq!(
        map.chart_show,
        Some(MapChartMarkType::Cell(job.target.origin)),
        "a station the chart has not found opens on its cell"
    );
    assert_eq!(map.chart_job, None);
}

/// A delivery is about no body: its Map, offered or held, opens the Sectors
/// view on the cell of the station that posted it, a held one's row lit.
#[test]
fn a_delivery_s_map_opens_the_posting_station_s_cell() {
    let mut app = pane_app();
    app.init_resource::<MapRuntime>();
    app.insert_resource(InterfacePaneType::Jobs);
    let player = pane_player(&mut app);
    let station = pane_station(&mut app);
    pane_dock(&mut app, player, station);
    let offer = app
        .world()
        .get::<JobBoard>(station)
        .expect("the station posts a board")
        .0[0]
        .clone();
    let poster = GeneratedBodyId::new(SectorCoord::new(2, 0, -1), "cluster_2_0_n1_station", 0);
    let held = Job {
        job_id: None,
        item_ask_cr: 0,
        target_sections: 0,
        id: JobId::slot(poster.clone(), 0, 0),
        target: poster.clone(),
        ..offer.clone()
    };
    app.world_mut().resource_mut::<Jobs>().accept(held.clone());
    app.update();

    pane_press(&mut app, &format!("{JOB_OFFER_MAP_PREFIX}0"));
    let map = app.world().resource::<MapRuntime>();
    assert_eq!(
        map.chart_show,
        Some(MapChartMarkType::Cell(offer.id.poster.origin))
    );
    assert_eq!(map.chart_job, None);

    pane_press(&mut app, &format!("{JOB_MAP_PREFIX}0"));
    let map = app.world().resource::<MapRuntime>();
    assert_eq!(map.chart_show, Some(MapChartMarkType::Cell(poster.origin)));
    assert_eq!(map.chart_job, Some(held.id));
}

/// The gate on the node named `name`; a verb with none works.
fn gate_of(app: &mut App, name: &str) -> VerbGate {
    let world = app.world_mut();
    world
        .query::<(&Name, Option<&VerbGate>)>()
        .iter(world)
        .find(|(each, _)| each.as_str() == name)
        .map(|(_, gate)| gate.cloned().unwrap_or(VerbGate::Ready))
        .unwrap_or_else(|| panic!("the pane draws {name}"))
}

/// The hover on the node named `name`; empty for none.
fn hint_of(app: &mut App, name: &str) -> String {
    let world = app.world_mut();
    world
        .query::<(&Name, &Tooltip)>()
        .iter(world)
        .find(|(each, _)| each.as_str() == name)
        .map(|(_, hint)| hint.0.clone())
        .unwrap_or_default()
}

/// Assert each exported row is a drawn row and its verbs are the buttons
/// drawn under it, in order, with the drawn gate and hover.
fn assert_rows_drawn(app: &mut App, panel: &str, rows: &[(String, Vec<VerbView>)]) {
    let names: Vec<String> = rows.iter().map(|(row, _)| row.clone()).collect();
    assert_eq!(names, pane_rows(app, panel), "{panel}: the drawn rows");
    for (row, verbs) in rows {
        let buttons: Vec<String> = verbs
            .iter()
            .filter_map(|verb| verb.button.clone())
            .collect();
        assert_eq!(buttons, verbs_under(app, row), "{row}: the drawn verbs");
        for verb in verbs {
            let Some(button) = &verb.button else {
                continue;
            };
            let (state, tag) = match gate_of(app, button) {
                VerbGate::Ready => (VerbStateType::Ready, None),
                VerbGate::Disabled => (VerbStateType::Disabled, None),
                VerbGate::Tagged(word) => (VerbStateType::Tagged, Some(word)),
                VerbGate::Hidden => panic!("{button}: an exported verb is shown"),
            };
            assert_eq!((verb.state, verb.tag), (state, tag), "{button}: the gate");
            assert_eq!(verb.hint, hint_of(app, button), "{button}: the hover");
        }
    }
}

/// The player view's Jobs block is the pane's own last-built model: docked
/// at a board with a hail offer and a held job, every row and verb it lists
/// is the one drawn, with the drawn gate and hover, and it names no entity.
#[test]
fn the_jobs_export_lists_the_drawn_rows_and_verbs_docked_at_a_board() {
    let mut app = pane_app();
    let player = pane_player(&mut app);
    let station = pane_station(&mut app);
    pane_dock(&mut app, player, station);
    let (record, _) = pane_hail(HailJobType::Distress);
    let (_, held) = pane_hail(HailJobType::Supply);
    let held = Job {
        id: JobId::slot(held.id.poster.clone(), 7, 0),
        ..held
    };
    app.insert_resource(record);
    app.world_mut().resource_mut::<Jobs>().accept(held);
    app.update();
    app.update();

    let view = observe_jobs(app.world()).expect("the pane has built its sections");
    assert!(view.board.is_some(), "docked at a board, the head names it");
    assert_eq!(view.available.len(), 2, "the hail offer, then the board's");
    assert!(view.available[0].hail && !view.available[1].hail);
    assert_eq!(view.available[1].reward, "146 cr");
    assert_eq!(view.assigned.len(), 1);
    let available: Vec<(String, Vec<VerbView>)> = view
        .available
        .iter()
        .map(|row| (row.row.clone(), row.verbs.clone()))
        .collect();
    assert_rows_drawn(&mut app, JOBS_AVAILABLE, &available);
    let assigned: Vec<(String, Vec<VerbView>)> = view
        .assigned
        .iter()
        .map(|row| (row.row.clone(), row.verbs.clone()))
        .collect();
    assert_rows_drawn(&mut app, JOBS_ASSIGNED, &assigned);

    let text = format!("{view:?}");
    for entity in [player, station] {
        assert!(!text.contains(&format!("{entity:?}")), "no entity: {text}");
        assert!(
            !text.contains(&entity.to_bits().to_string()),
            "no entity: {text}"
        );
    }
}

/// Away from any board and with no offer, the Jobs block lists no board
/// and no Available row.
#[test]
fn the_jobs_export_lists_no_board_and_no_offer_undocked() {
    let mut app = pane_app();
    pane_player(&mut app);
    pane_station(&mut app);
    app.update();
    app.update();

    let view = observe_jobs(app.world()).expect("the pane has built its sections");
    assert_eq!(view.board, None);
    assert!(view.available.is_empty() && view.assigned.is_empty());
    assert!(pane_rows(&mut app, JOBS_AVAILABLE).is_empty());
}

/// The player's credits, the station's credits, the Iron ore aboard and
/// whether the job is completed: the state a hand-in writes.
fn hand_in_state(app: &mut App, player: Entity, job: &Job) -> (u32, u32, u32, bool) {
    let iron = ItemDesignId::from("base/IronOre");
    let world = app.world_mut();
    let station_cr = world
        .query_filtered::<&ShipCredits, With<StationMarker>>()
        .single(world)
        .expect("the fixture spawns one station")
        .0;
    (
        world.get::<ShipCredits>(player).expect("credits").0,
        station_cr,
        world
            .get::<ShipInventory>(player)
            .expect("a hold")
            .count(&iron),
        world.resource::<Jobs>().is_completed(&job.id),
    )
}

/// A hand-in run at once makes the change the pane's hand-in makes, and
/// the job event has fired when the call returns.
#[test]
fn a_hand_in_run_at_once_writes_what_the_pane_s_hand_in_writes_before_it_returns() {
    #[derive(Resource, Default)]
    struct HandedIn(u32);

    let mut pane = jobs_app();
    let (pane_player, pane_job) = hand_in_fixture(&mut pane, neutral_civilization());
    pane.world_mut().write_message(JobHandInCommand {
        id: pane_job.id.clone(),
    });
    pane.update();

    let mut direct = jobs_app();
    direct.init_resource::<HandedIn>();
    direct.add_observer(|_: On<JobHandedIn>, mut handed_in: ResMut<HandedIn>| {
        handed_in.0 += 1;
    });
    let (player, job) = hand_in_fixture(&mut direct, neutral_civilization());
    let done = run_job_operation(direct.world_mut(), JobOperationType::HandIn, &job.id)
        .expect("the fixture's hand-in is allowed");
    assert_eq!(done.credits_cr, 146);
    assert_eq!(direct.world().resource::<HandedIn>().0, 1);
    assert_eq!(
        hand_in_state(&mut direct, player, &job),
        hand_in_state(&mut pane, pane_player, &pane_job)
    );
    assert_eq!(
        hand_in_state(&mut direct, player, &job),
        (2_146, 10_000, 0, true)
    );
}

/// A hand-in one ore short names the item and both counts and moves no
/// goods and no credits.
#[test]
fn a_hand_in_short_of_goods_names_the_counts_and_moves_nothing() {
    let mut app = jobs_app();
    let (player, job) = hand_in_fixture(&mut app, neutral_civilization());
    let iron = ItemDesignId::from("base/IronOre");
    app.world_mut()
        .get_mut::<ShipInventory>(player)
        .expect("a hold")
        .remove(&iron, 1);

    assert_eq!(
        run_job_operation(app.world_mut(), JobOperationType::HandIn, &job.id),
        Err(JobOperationRefusalType::HandIn(
            JobHandInRefusalType::ShortItems {
                item: iron,
                need: 4,
                have: 3,
            }
        ))
    );
    assert_eq!(
        hand_in_state(&mut app, player, &job),
        (2_000, 10_000, 3, false)
    );
    assert!(app.world().resource::<Jobs>().holds(&job.id));
}

/// A hand-in or a drop of a job the player does not hold refuses as not
/// held and changes nothing.
#[test]
fn a_hand_in_or_drop_of_a_job_not_held_refuses_as_not_held() {
    let mut app = jobs_app();
    let (player, job) = hand_in_fixture(&mut app, neutral_civilization());
    let other = JobId::slot(job.id.poster.clone(), 1, 0);

    for operation in [JobOperationType::HandIn, JobOperationType::Drop] {
        assert_eq!(
            run_job_operation(app.world_mut(), operation, &other),
            Err(JobOperationRefusalType::NotHeld)
        );
    }
    assert_eq!(
        hand_in_state(&mut app, player, &job),
        (2_000, 10_000, 4, false)
    );
    assert!(!app.world().resource::<Jobs>().is_dropped(&other));
}

/// An accept of an offer the docked board does not post refuses as off
/// the board; undocked, it refuses as not docked. Neither holds the job.
#[test]
fn an_accept_off_the_board_or_undocked_refuses_and_holds_nothing() {
    let mut app = jobs_app();
    let (player, _, job) = offer_fixture(&mut app, 2_000, 10_000);
    post_current(&mut app, &job);

    assert_eq!(
        run_job_operation(app.world_mut(), JobOperationType::Accept, &job.id),
        Err(JobOperationRefusalType::OffBoard)
    );
    app.world_mut().entity_mut(player).remove::<DockedShip>();
    assert_eq!(
        run_job_operation(app.world_mut(), JobOperationType::Accept, &job.id),
        Err(JobOperationRefusalType::NotDocked)
    );
    assert!(!app.world().resource::<Jobs>().holds(&job.id));
}

/// A command names an offer by its place in the list the pane draws, the
/// hail offer first, and a held job by the code the pane shows. The hail
/// row refuses, a number past the list names its length, and the board
/// row accepts as the pane's Accept does, then drops by its code in any
/// case.
#[test]
fn a_job_command_names_the_pane_s_rows_by_number_and_code() {
    let mut app = pane_app();
    let player = pane_player(&mut app);
    let station = pane_station(&mut app);
    pane_dock(&mut app, player, station);
    let (record, _) = pane_hail(HailJobType::Distress);
    app.insert_resource(record);
    app.update();

    let pane = observe_jobs(app.world()).expect("the pane is built");
    let view = jobs_view(app.world_mut()).expect("a run lists jobs");
    assert_eq!(
        view.available, pane.available,
        "the command reads the pane's rows"
    );
    assert!(view.available[0].hail);

    let refusal = |result: Result<JobOperationDone, JobCommandRefusal>| {
        result.expect_err("the command refuses")
    };
    let hail = refusal(run_job_command(
        app.world_mut(),
        JobVerbType::Refresh,
        &JobRowType::Offer(0),
    ));
    assert_eq!(hail.refusal, JobCommandRefusalType::HailRefresh);
    let board = refusal(run_job_command(
        app.world_mut(),
        JobVerbType::Decline,
        &JobRowType::Offer(1),
    ));
    assert_eq!(board.refusal, JobCommandRefusalType::NotHail);
    let past = refusal(run_job_command(
        app.world_mut(),
        JobVerbType::Accept,
        &JobRowType::Offer(2),
    ));
    assert_eq!(past.refusal, JobCommandRefusalType::NoOffer { rows: 2 });
    assert_eq!(
        past.reason,
        "No such offer; the list has 2, numbered from 1"
    );

    let accepted = run_job_command(app.world_mut(), JobVerbType::Accept, &JobRowType::Offer(1))
        .expect("the board offer accepts");
    assert_eq!(accepted.title, view.available[1].title);
    assert_eq!(accepted.code.as_deref(), Some("JOB-1"));
    app.update();
    let pane = observe_jobs(app.world()).expect("the pane is built");
    assert_eq!(pane.assigned[0].code, "JOB-1");

    let dropped = run_job_command(
        app.world_mut(),
        JobVerbType::Drop,
        &JobRowType::Held("job-1".to_string()),
    )
    .expect("a held job drops");
    assert_eq!(dropped.code.as_deref(), Some("JOB-1"));
    assert!(app.world().resource::<Jobs>().held().is_empty());
    let gone = refusal(run_job_command(
        app.world_mut(),
        JobVerbType::HandIn,
        &JobRowType::Held("JOB-1".to_string()),
    ));
    assert_eq!(gone.reason, "You hold no jobs");
}

/// A hand-in named by code while one ore short refuses with the shortfall
/// in the player's words and moves no goods and no credits.
#[test]
fn a_hand_in_by_code_short_of_goods_says_what_is_short_and_moves_nothing() {
    let mut app = jobs_app();
    app.init_resource::<GoalProgress>();
    app.init_resource::<GoalRecord>();
    app.init_resource::<Encounters>();
    let (player, job) = hand_in_fixture(&mut app, neutral_civilization());
    let iron = ItemDesignId::from("base/IronOre");
    app.world_mut()
        .get_mut::<ShipInventory>(player)
        .expect("a hold")
        .remove(&iron, 1);

    let refused = run_job_command(
        app.world_mut(),
        JobVerbType::HandIn,
        &JobRowType::Held("JOB-1".to_string()),
    )
    .expect_err("one ore short");
    assert_eq!(refused.reason, "Short of Iron ore: needs 4, you have 3");
    assert_eq!(
        hand_in_state(&mut app, player, &job),
        (2_000, 10_000, 3, false)
    );
}

/// The world runs behind the interface, so an offer's window counts down
/// while the player clicks. A click is a press and a release on one button,
/// so the button under the press must still be there at the release.
#[test]
fn a_real_click_accepts_an_offer_while_its_window_counts_down() {
    let mut rig = pane_pointer_rig();
    fit_jobs(&mut rig.app);
    fit_jobs_pane(&mut rig.app);
    // Forty play seconds a frame: the bar moves on every frame, and the
    // minutes it reads change between the press and the release.
    rig.app
        .add_systems(Update, |mut clock: ResMut<WorldClock>| {
            clock.play_seconds += 40.0;
        });
    let player = pane_player(&mut rig.app);
    let station = pane_station(&mut rig.app);
    pane_dock(&mut rig.app, player, station);
    let content = rig.content_root;
    rig.app
        .world_mut()
        .commands()
        .entity(content)
        .with_children(jobs_body);
    rig.app.world_mut().flush();
    settle(&mut rig.app);

    let world = rig.app.world_mut();
    let at = world
        .query_filtered::<&UiGlobalTransform, With<JobActionButton>>()
        .iter(world)
        .map(|place| place.translation)
        .next()
        .expect("the docked board draws an Accept");
    click_at(&mut rig, at);
    let held = rig.app.world().resource::<Jobs>().holds(&JobId::slot(
        GeneratedBodyId::new(SectorCoord::ORIGIN, "cluster_0_0_0_station", 0),
        0,
        0,
    ));
    assert!(held, "the click accepts the job");
}

/// An offer's bar moves a minute at a time, as the words beside it do, so a
/// second of countdown rebuilds no row.
#[test]
fn an_offer_s_row_stands_while_its_minutes_read_the_same() {
    let mut app = pane_app();
    let player = pane_player(&mut app);
    let station = pane_station(&mut app);
    pane_dock(&mut app, player, station);
    app.world_mut().resource_mut::<WorldClock>().play_seconds = 5.0;
    app.update();
    let accept = |app: &mut App| {
        let world = app.world_mut();
        world
            .query_filtered::<Entity, With<JobActionButton>>()
            .iter(world)
            .next()
            .expect("the docked board draws an Accept")
    };
    let drawn = accept(&mut app);
    app.world_mut().resource_mut::<WorldClock>().play_seconds = 6.0;
    app.update();
    assert_eq!(accept(&mut app), drawn);
}
