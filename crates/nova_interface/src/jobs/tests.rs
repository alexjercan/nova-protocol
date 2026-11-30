//! The Jobs pane's handler, view and page tests.

use core::time::Duration;
use std::collections::BTreeMap;

use bevy::{asset::AssetPlugin, time::TimeUpdateStrategy};
use nova_gameplay::test_support::test_items;
use nova_ship::prelude::*;
use nova_world_base::prelude::{CivilizationField, CivilizationStatusType};

use super::*;
use crate::pointer_rig::{hear_ui_cues, take_cues};

/// A price table with every factor at one: the hand-in reads only its
/// offer window.
fn price_table() -> PriceTable {
    PriceTable {
        clamp: PriceClamp {
            min: 0.25,
            max: 3.0,
        },
        scarcity: ScarcityRule {
            starved: PriceFactor::ONE,
            glut: PriceFactor::ONE,
            glut_share: 3.0,
            unkept: PriceFactor::ONE,
        },
        restock: RestockRule {
            recovery_seconds: 1_200.0,
        },
        jobs: JobOfferRule {
            offer_seconds: 1_200.0,
            escort_offer_seconds: 3_600.0,
        },
        stations: StationEconomyRule {
            fee_share_per_run: 0.02,
            patrol_shift_seconds: 3_600.0,
            settle_step_seconds: 60.0,
            mine_seconds: 600.0,
            unload_seconds: 60.0,
            worker_cruise_mps: 100.0,
            unkept_target: 1_000_000,
            slot_prices_cr: vec![10_000, 15_000, 25_000],
        },
        clusters: Vec::new(),
        roles: Vec::new(),
    }
}

/// The job handler and the cue player on a manual real clock, with the
/// UI sound bank captured and no UI tree: the cue must not need the pane.
fn jobs_app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()));
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
        0.5,
    )));
    app.insert_resource(test_items());
    app.insert_resource(GamePriceTable(price_table()));
    app.init_resource::<JobsRuntime>();
    app.init_resource::<BalanceCountUp>();
    app.init_resource::<Chart>();
    app.init_resource::<Jobs>();
    app.init_resource::<JobPostings>();
    app.init_resource::<WorldClock>();
    app.init_resource::<CivilizationStances>();
    app.add_message::<JobAcceptCommand>();
    app.add_message::<JobHandInCommand>();
    app.add_message::<JobDropCommand>();
    app.add_message::<JobOfferRefreshCommand>();
    app.add_systems(Update, (apply_job_commands, play_jobs_cue).chain());
    hear_ui_cues(&mut app);
    // The first frame advances the clock by nothing.
    app.update();
    app
}

/// A living civilization whose seeded stance is Neutral: one step up is
/// Ally.
fn neutral_civilization() -> CivilizationId {
    for seed in 0..64u32 {
        let field = CivilizationField::new(seed);
        for x in -2..=2i32 {
            for y in -2..=2i32 {
                for z in -2..=2i32 {
                    let civilization = field.civilization([x, y, z]);
                    if civilization.status == CivilizationStatusType::Living
                        && civilization.stance == StanceType::Neutral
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
    let iron = ItemDesignId::from(ItemRoleType::IronOre.id());
    let station_id = GeneratedBodyId::new(SectorCoord::ORIGIN, "cluster_0_0_0_station", 0);
    let job = Job {
        id: JobId::slot(station_id.clone(), 0, 0),
        kind: JobType::Procure {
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
    let mut stances = world.resource_mut::<CivilizationStances>();
    for _ in 1..MERIT_STEP {
        assert_eq!(
            record_merit(&mut stances, civilization, 0.0),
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
            StationServices(vec![StationServiceType::Jobs]),
            StationBuilds(Vec::new()),
            JobBoard(Vec::new()),
            TraderMarket {
                profile: None,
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
            StationServices(vec![StationServiceType::Jobs]),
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
            StationServices(vec![StationServiceType::Jobs]),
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
    let iron = ItemDesignId::from(ItemRoleType::IronOre.id());
    let filler = |slot: u32| Job {
        id: JobId::slot(job.id.poster.clone(), slot, 0),
        kind: JobType::Procure {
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
        id: JobId::scenario(station_id.clone(), "walk"),
        kind: JobType::Procure {
            item: ItemDesignId::from(ItemRoleType::IronOre.id()),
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
    let iron = ItemDesignId::from(ItemRoleType::IronOre.id());
    // The fixture's hold takes 100 kg.
    let one_g = test_items().design(&iron).stack_mass_g(1);
    let count = u32::try_from(100_000 / one_g + 1).expect("a small count");
    let job = Job {
        id: JobId::scenario(station_id.clone(), "heavy"),
        kind: JobType::Procure { item: iron, count },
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
/// `StanceChanged` with its step up.
#[test]
fn a_hand_in_that_steps_a_stance_raises_one_stance_changed() {
    #[derive(Resource, Default)]
    struct StanceSteps(Vec<StanceStep>);

    let civilization = neutral_civilization();
    let mut app = jobs_app();
    app.init_resource::<StanceSteps>();
    app.add_observer(
        |changed: On<StanceChanged>, mut steps: ResMut<StanceSteps>| {
            steps.0.push(changed.0);
        },
    );
    let (_, job) = hand_in_fixture(&mut app, civilization);

    app.world_mut()
        .write_message(JobHandInCommand { id: job.id });
    app.update();
    app.update();
    assert_eq!(
        app.world().resource::<StanceSteps>().0,
        [StanceStep {
            civilization,
            from: StanceType::Neutral,
            to: StanceType::Ally,
        }]
    );
}

#[test]
fn a_board_disables_the_accept_of_a_job_the_hull_cannot_do_and_tags_a_gone_target() {
    assert_eq!(
        board_listing(Err(BoardAcceptRefusalType::Hull(
            JobHullRefusalType::NoWeapon
        ))),
        VerbGate::Disabled,
        "Ship needs names the part the hull lacks, in red"
    );
    assert_eq!(
        board_listing(Err(BoardAcceptRefusalType::Accept(
            JobAcceptRefusalType::TargetGone
        ))),
        VerbGate::Tagged("GONE"),
        "a fit job with a gone target is listed tagged"
    );
    assert_eq!(
        board_listing(Ok(())),
        VerbGate::Ready,
        "a fit, open job lists with Accept"
    );
}

#[test]
fn a_cell_distance_reads_this_sector_or_whole_kilometres_from_the_player_s_cell() {
    let edge = Meters(40_000.0);
    let here = SectorCoord::new(1, 0, -2);
    assert_eq!(
        cell_distance_text(Some(here), here, edge).as_deref(),
        Some("this sector")
    );
    assert_eq!(
        cell_distance_text(Some(here), SectorCoord::new(1, 0, 0), edge).as_deref(),
        Some("80 km")
    );
    assert_eq!(
        cell_distance_text(Some(here), SectorCoord::new(4, 4, -2), edge).as_deref(),
        Some("200 km"),
        "a diagonal reads the straight line"
    );
    assert_eq!(
        cell_distance_text(None, here, edge),
        None,
        "no player cell, no distance"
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

#[test]
fn the_detail_lists_each_term_that_pays_and_none_for_a_reward_of_one_term() {
    let station = GeneratedBodyId::new(SectorCoord::ORIGIN, "cluster_0_0_0_station", 0);
    let id = JobId::slot(station.clone(), 0, 0);
    let escort = Job {
        id: id.clone(),
        kind: JobType::Escort {
            hauler: GeneratedBodyId::new(SectorCoord::ORIGIN, "hauler", 0),
            cargo_cr: 1_200,
            raiders: 2,
        },
        target: station.clone(),
        leg_m: 12_000,
        threat: 4,
        reward: JobReward {
            base_cr: 250,
            goods_cr: 300,
            range_cr: 360,
            threat_cr: 1_200,
        },
    };
    let rows: Vec<(String, String)> = reward_term_rows(&escort)
        .into_iter()
        .map(|row| (row.label, row.value))
        .collect();
    assert_eq!(
        rows,
        [
            ("Base".to_string(), "250".to_string()),
            ("Cargo".to_string(), "300".to_string()),
            ("Range 12 km".to_string(), "360".to_string()),
            ("Threat 4".to_string(), "1,200".to_string()),
        ]
    );

    let procure = Job {
        id: id.clone(),
        kind: JobType::Procure {
            item: ItemDesignId::from(ItemRoleType::IronOre),
            count: 4,
        },
        target: station.clone(),
        leg_m: 0,
        threat: 0,
        reward: JobReward {
            base_cr: 100,
            goods_cr: 46,
            range_cr: 0,
            threat_cr: 0,
        },
    };
    let labels: Vec<String> = reward_term_rows(&procure)
        .into_iter()
        .map(|row| row.label)
        .collect();
    assert_eq!(
        labels,
        ["Base", "Goods"],
        "a term that pays nothing has no row"
    );

    let flat = Job {
        reward: JobReward::flat(90),
        ..procure
    };
    assert_eq!(reward_term_rows(&flat), [], "the total already says it");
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
    app.insert_resource(InterfaceIcons::blank());
    app.init_resource::<GoalProgress>();
    app.init_resource::<GoalRecord>();
    app.init_resource::<Encounters>();
    app.add_message::<HailAnswerCommand>();
    app.add_systems(Update, update_jobs_pane.after(apply_job_commands));
    app.world_mut()
        .commands()
        .spawn(Node::default())
        .with_children(jobs_body);
    app.world_mut().flush();
    app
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
        id: JobId::slot(station_id.clone(), 0, 0),
        kind: JobType::Procure {
            item: ItemDesignId::from(ItemRoleType::IronOre.id()),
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
            StationServices(vec![StationServiceType::Jobs]),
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
    assert_eq!(
        pane_gate(&mut app, &format!("{JOB_HAND_IN_PREFIX}0")),
        VerbGate::Hidden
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
    // Docked at the station, its board's offer is the first row: the held
    // job stays picked.
    app.world_mut().resource_mut::<JobsRuntime>().picked = Some(JobsPickType::Job(job.id.clone()));
    let hand_in = format!("{JOB_HAND_IN_PREFIX}0");
    app.update();
    assert_eq!(pane_gate(&mut app, &hand_in), VerbGate::Hidden, "in space");

    pane_dock(&mut app, player, station);
    app.update();
    assert_eq!(
        pane_gate(&mut app, &hand_in),
        VerbGate::Hidden,
        "no station hands a hail job in"
    );

    pane_dock(&mut app, player, caller);
    app.update();
    assert_eq!(
        pane_gate(&mut app, &hand_in),
        VerbGate::Disabled,
        "the hold is short"
    );

    app.world_mut()
        .get_mut::<ShipInventory>(player)
        .unwrap()
        .add(&test_items(), &item, count);
    app.update();
    assert_eq!(pane_gate(&mut app, &hand_in), VerbGate::Ready);

    let world = app.world_mut();
    let button = world
        .query::<(Entity, &Name)>()
        .iter(world)
        .find(|(_, name)| name.as_str() == hand_in)
        .map(|(entity, _)| entity)
        .expect("the held job's detail shows Hand in");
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
                line: GoalLine::new("Bounties handed in", 3, 3),
                reward_cr: 3_000,
            },
            GoalStep {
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
    assert!(app.world().resource::<GoalRecord>().paid_at.is_empty());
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
    assert_eq!(app.world().resource::<GoalRecord>().paid_at, vec![120.0]);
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
    assert_eq!(app.world().resource::<GoalRecord>().paid_at, vec![120.0]);
    assert_eq!(app.world().resource::<HeardHandIns>().0.len(), 1);
}

/// The Goal section lists every step in chain order under the role's name:
/// a paid step with how long ago it was paid, the current step ready once
/// met and not while short, a later step after it; a step not paid reads
/// `Anywhere`.
#[test]
fn the_goal_section_reads_paid_current_and_later_steps() {
    let progress = |stations: u64| GoalProgress {
        role: "Bounty hunter".to_string(),
        title: "A kill list".to_string(),
        steps: vec![
            GoalStep {
                line: GoalLine::new("Bounties handed in", 3, 3),
                reward_cr: 3_000,
            },
            GoalStep {
                line: GoalLine::new("Stations owned", stations, 1),
                reward_cr: 10_000,
            },
        ],
    };
    let record = |paid_at: Vec<f64>| GoalRecord {
        paid_at,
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
        GoalView::of(progress, record, &objectives, 3_720.0).expect("a goal section")
    };
    let states = |view: &GoalView| view.steps.iter().map(|step| step.state).collect::<Vec<_>>();

    let fresh = view(&progress(0), &record(Vec::new()));
    assert_eq!(
        states(&fresh),
        [
            GoalStepStateType::Current { ready: true },
            GoalStepStateType::Later
        ]
    );
    assert_eq!(fresh.paid, 0);
    assert_eq!(fresh.role, "Bounty hunter");
    assert_eq!(fresh.steps[1].code, "GOAL-2");
    assert_eq!(
        fresh
            .steps
            .iter()
            .map(|step| step.place.as_str())
            .collect::<Vec<_>>(),
        ["Anywhere", "Anywhere"],
        "a step not paid hands in from anywhere"
    );

    let one = view(&progress(0), &record(vec![60.0]));
    assert_eq!(
        states(&one),
        [
            GoalStepStateType::Paid(60.0),
            GoalStepStateType::Current { ready: false }
        ]
    );

    let met = view(&progress(1), &record(vec![60.0, 90.0]));
    assert_eq!(
        states(&met),
        [GoalStepStateType::Paid(60.0), GoalStepStateType::Paid(90.0)]
    );
    assert_eq!(met.paid, 2);
    assert_eq!(
        met.steps
            .iter()
            .map(|step| step.place.as_str())
            .collect::<Vec<_>>(),
        ["Paid 1 h ago", "Paid 1 h ago"],
        "a paid step reads how long ago it was paid"
    );
    assert_eq!(
        GoalView::of(&GoalProgress::default(), &record(Vec::new()), &[], 0.0),
        None,
        "no goal, no block"
    );
}

/// A row press picks its job and paints only that row lit; the detail then
/// carries that job's verbs, so a held job's Hand in shows only while it is
/// the pick. Accept and Drop stay in their rows whatever the pick.
#[test]
fn a_row_press_picks_its_job_and_the_detail_follows_it() {
    let mut app = pane_app();
    pane_player(&mut app);
    let (record, offer) = pane_hail(HailJobType::Distress);
    let (_, held) = pane_hail(HailJobType::Supply);
    let held = Job {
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
        Some(JobsPickType::Job(offer.id.clone())),
        "with no pick, the first row is the pick"
    );
    let accept = format!("{JOB_ACCEPT_PREFIX}0");
    let drop = format!("{JOB_DROP_PREFIX}0");
    let hand_in = format!("{JOB_HAND_IN_PREFIX}0");
    assert!(pane_has(&mut app, &accept) && pane_has(&mut app, &drop));
    assert!(pane_has(&mut app, &hand_in), "the held row ends in Hand in");
    assert_eq!(hand_ins_under(&mut app, &available), 0, "an offer has none");
    assert_eq!(hand_ins_under(&mut app, JOBS_DETAIL), 0);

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
    assert_eq!(hand_ins_under(&mut app, &assigned), 1);
    assert_eq!(
        hand_ins_under(&mut app, JOBS_DETAIL),
        0,
        "a held job's detail has no Hand in: its row has"
    );
    assert!(pane_has(&mut app, &available), "a pick filters no row out");
}

/// A row's Drop only asks and Back only cancels the ask: the job stays
/// held. Confirm after Drop drops it with no payout.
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

    pane_press(&mut app, &drop);
    app.update();
    assert!(kept(&app), "Drop keeps the job and the balance");
    assert!(
        pane_has(&mut app, JOB_ASK_CONFIRM) && pane_has(&mut app, JOB_ASK_BACK),
        "Drop asks: Confirm and Back stand in its place"
    );
    assert!(!pane_has(&mut app, &drop));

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

/// An offer row's Accept hover reads the reward and its paid Drop's the
/// fee, and a disabled icon keeps its number: here the hull lacks the
/// docking section a distress call asks for, and the balance is short of
/// the fee. A held job's Drop and the hail offer's Decline cost nothing.
#[test]
fn a_row_icon_hover_reads_its_credits_even_while_the_icon_is_disabled() {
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
    assert_eq!(pane_hint(&mut app, &accept), "Pays 146 cr");
    assert_eq!(pane_gate(&mut app, &refresh), VerbGate::Disabled);
    assert_eq!(pane_hint(&mut app, &refresh), "Costs 100 cr");

    let mut app = pane_app();
    let (record, _) = pane_hail(HailJobType::Distress);
    app.insert_resource(record);
    drop_fixture(&mut app, 2_000, 0, false);
    app.update();
    assert_eq!(pane_hint(&mut app, JOB_HAIL_DECLINE), "Costs 0 cr");
    assert_eq!(
        pane_hint(&mut app, &format!("{JOB_DROP_PREFIX}0")),
        "Costs 0 cr"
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

/// Ship needs names the part a job asks of a hull, and the part this hull
/// lacks when it cannot take the job.
#[test]
fn ship_needs_names_the_part_a_job_asks_and_the_part_the_hull_lacks() {
    let station = GeneratedBodyId::new(SectorCoord::ORIGIN, "cluster_0_0_0_station", 0);
    let iron = ItemDesignId::from(ItemRoleType::IronOre);
    let procure = JobType::Procure {
        item: iron.clone(),
        count: 2,
    };
    let recover = JobType::Recover {
        wreck: station.clone(),
        wreck_name: "Wreck".to_string(),
        item: iron,
        count: 1,
    };
    let neutralize = JobType::Neutralize {
        hull: station,
        hull_name: "Raider".to_string(),
    };
    let read = |kind: &JobType, refusal: Option<&JobHullRefusalType>| {
        let needs = ship_needs(kind, refusal);
        (needs.word, needs.short)
    };
    assert_eq!(read(&procure, None), ("-", false), "any hull hauls");
    assert_eq!(read(&recover, None), ("Docking", false));
    assert_eq!(read(&neutralize, None), ("Weapon", false));
    assert_eq!(
        read(&neutralize, Some(&JobHullRefusalType::NoWeapon)),
        ("Weapon", true)
    );
    assert_eq!(
        read(&recover, Some(&JobHullRefusalType::NoClamp)),
        ("Docking", true)
    );
    assert_eq!(
        read(
            &procure,
            Some(&JobHullRefusalType::HoldTooSmall {
                need_g: 2_000,
                have_g: 500
            })
        ),
        ("Hold", true)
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
/// marks it done; then its Assigned row and its detail read `Done` in
/// open space, far from where it hands in.
#[test]
fn a_done_job_reads_done_in_its_row_and_detail_away_from_its_hand_in() {
    let mut app = pane_app();
    let (_, _, job) = drop_fixture(&mut app, 2_000, 0, false);
    app.update();
    let row = format!("{JOBS_ASSIGNED_ROW_PREFIX}0");
    assert!(chips_under(&mut app, &row).is_empty(), "not done: no chip");
    assert!(chips_under(&mut app, JOBS_DETAIL).is_empty());

    app.world_mut().resource_mut::<Jobs>().mark_done(&job.id);
    app.update();
    assert_eq!(chips_under(&mut app, &row), ["Done"]);
    assert_eq!(chips_under(&mut app, JOBS_DETAIL), ["Done"]);
    assert_eq!(
        pane_gate(&mut app, &format!("{JOB_HAND_IN_PREFIX}0")),
        VerbGate::Hidden,
        "Hand in waits for the dock at its station"
    );
}

/// Docked at the station a distress call hands in at, the job not yet done
/// reads no `Done` and no lit state: `here` only names the place, and Hand
/// in stands disabled. The caller's dock marks it done: then `Done`, and
/// Hand in works.
#[test]
fn docked_at_its_hand_in_a_job_reads_done_only_once_its_work_is_done() {
    let mut app = pane_app();
    let (_, _, job) = drop_fixture(&mut app, 2_000, 1_000, true);
    app.world_mut().resource_mut::<JobsRuntime>().picked = Some(JobsPickType::Job(job.id.clone()));
    app.update();
    let row = format!("{JOBS_ASSIGNED_ROW_PREFIX}0");
    assert!(chips_under(&mut app, &row).is_empty(), "here, not done");
    assert!(chips_under(&mut app, JOBS_DETAIL).is_empty());
    let hand_in = format!("{JOB_HAND_IN_PREFIX}0");
    assert_eq!(pane_gate(&mut app, &hand_in), VerbGate::Disabled);
    assert_eq!(
        pane_tooltip(&mut app, &hand_in),
        accept_hint(job.reward.total_cr().into()),
        "a disabled Hand in keeps its hover: the reward"
    );

    app.world_mut().resource_mut::<Jobs>().mark_done(&job.id);
    app.update();
    assert_eq!(chips_under(&mut app, &row), ["Done"]);
    assert_eq!(pane_gate(&mut app, &hand_in), VerbGate::Ready);
}

/// A held recovery whose units taken off its wreck are all aboard reads
/// `Done` in its row and its detail, with no undock: only the hand-in is
/// left. It reads no `Done` again once some leave the hold.
#[test]
fn a_recovery_with_its_stack_aboard_reads_done_until_the_stack_leaves() {
    let mut app = pane_app();
    let station = GeneratedBodyId::new(SectorCoord::ORIGIN, "cluster_0_0_0_station", 0);
    let plate = ItemDesignId::from(ItemRoleType::HullPlate.id());
    let job = Job {
        id: JobId::slot(station.clone(), 0, 0),
        kind: JobType::Recover {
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
    app.world_mut().resource_mut::<JobsRuntime>().picked = Some(JobsPickType::Job(job.id.clone()));
    app.update();
    let row = format!("{JOBS_ASSIGNED_ROW_PREFIX}0");
    assert_eq!(chips_under(&mut app, &row), ["Done"], "3 / 3 aboard");
    assert_eq!(chips_under(&mut app, JOBS_DETAIL), ["Done"]);

    app.world_mut()
        .get_mut::<ShipInventory>(player)
        .expect("the player has a hold")
        .remove(&plate, 1);
    app.update();
    assert!(chips_under(&mut app, &row).is_empty(), "2 / 3 aboard");
    assert!(chips_under(&mut app, JOBS_DETAIL).is_empty());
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

/// A held job reads its `JOB-n` in its Assigned row and its detail head, as
/// the Map and the HUD chip call it, and its Show on map opens the Map on
/// its cell's job mark with its row lit.
#[test]
fn a_held_job_reads_its_code_and_show_on_map_lights_its_row_on_the_map() {
    let mut app = pane_app();
    app.init_resource::<MapRuntime>();
    app.insert_resource(InterfacePaneType::Jobs);
    let (_, _, job) = drop_fixture(&mut app, 2_000, 0, false);
    app.world_mut().resource_mut::<JobsRuntime>().picked = Some(JobsPickType::Job(job.id.clone()));
    app.update();
    let title = job.title(&test_items());
    let row = format!("{JOBS_ASSIGNED_ROW_PREFIX}0");
    assert!(
        texts_under(&mut app, &row).contains(&format!("JOB-1  {title}")),
        "{:?}",
        texts_under(&mut app, &row)
    );
    assert!(
        texts_under(&mut app, JOBS_DETAIL).contains(&"JOB-1".to_string()),
        "{:?}",
        texts_under(&mut app, JOBS_DETAIL)
    );

    pane_press(&mut app, JOB_SHOW_ON_MAP);
    let map = app.world().resource::<MapRuntime>();
    assert_eq!(map.chart_show, Some(MapChartMarkType::Jobs(job_cell(&job))));
    assert_eq!(map.chart_job, Some(job.id.clone()));
    assert_eq!(
        *app.world().resource::<InterfacePaneType>(),
        InterfacePaneType::Map
    );
}
