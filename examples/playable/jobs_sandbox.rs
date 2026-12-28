//! jobs_sandbox: the Jobs pane by hand, docked at SHOP with its board, two
//! held jobs and a role goal.
//!
//! The void is `shared/ships_stations_void.rs`'s base cast, whose module doc
//! lists its DISCLOSED FIXTURE STATE, with this example's jobs on top, landed
//! once the player docks at SHOP:
//!
//! - SHOP and HOME are on the chart with their names; HOME's chart entry
//!   lists [`HOME_HULL_PLATE`] Hull plate in stock. SHOP is living;
//! - SHOP's board posts three offers: Rations for SHOP, an Escort (the
//!   unarmed tender lacks the weapon it needs) and a recovery of
//!   [`RECOVER_COUNT`] Hull plate from the Drifting spar, a lootable,
//!   uncrewed spar with a port that drifts at [`WRECK_AT`] with the plates
//!   aboard (spawned through [`VoidExtras`], it wears its generated id once
//!   the jobs land);
//! - the player holds a procurement of [`PROCURE_COUNT`] Hull plate for SHOP
//!   with [`PROCURE_HAVE`] in the hold, and a distress call (a rescue) that
//!   HOME posted, already done: the dock with its caller is staged as done
//!   ([`Jobs::mark_done`]), and it hands in at HOME, 4 km off;
//! - the role goal is set by hand, as `track_role_goal` derives it while a
//!   world streams: an Industrial's three steps, the first paid.
//!
//! What to try:
//!
//! 1. `Tab`, then the Jobs tab: Available lists SHOP's three offers;
//!    Assigned lists the Hull plate run, its `4 / 10` red, and the rescue
//!    reading `Done`; Goal, headed `Build an industry`, lists three steps
//!    under its column heads. No row is picked until you press one;
//! 2. each row ends in its verbs: Map, then the row's verb and an X. An
//!    offer's verb is a check, Accept, and its X the paid Drop. A working
//!    Accept has no hover. The Escort's check is disabled and reads `Needs a
//!    weapon section`. A held job's verb is a station mark that reads `Hand
//!    in at <station>` until the hand-in works, then a green claim. An
//!    offer's X reads `Discard 100 cr`, a held job's `Discard`, as it is
//!    free. Both ask: Back in the verb's place keeps the job, Confirm, the X
//!    lit red, stands where the X was;
//! 3. hover the Hull plate run's `4 / 10`: it lists where to get Hull plate;
//! 4. the rescue reads `Done` with a mark for HOME: its claim shows only once
//!    you dock at HOME;
//! 5. accept the recovery: it reads `0 / 3`, though the hold carries Hull
//!    plate. Undock, dock at the Drifting spar, take one Hull plate on the
//!    Inventory tab: it reads `1 / 3`. Only plates taken off the spar and
//!    still aboard count.
//!
//! ```text
//! nix develop --command cargo run --example jobs_sandbox --features debug
//! ```
//!
//! No deadline ends the run unless `NOVA_AUTOPILOT=1` is set. Then a smoke
//! walk opens the Jobs tab, picks the Hull plate run, reads the three
//! sections, the run's sources hover, its station mark and no claim, asks
//! its row's Drop and backs out, picks the done rescue and reads `Done` in
//! its row with HOME's mark and no claim, picks the current goal step and
//! finds no claim. Then, through the pointer, it hovers the Rations Accept
//! and reads no hover, hovers the Escort's disabled Accept and reads its
//! refusal, clicks the Rations Accept and sees the job move to Assigned,
//! hovers the Escort's paid Drop and the Rations Drop and reads their costs,
//! clicks the Rations Drop, reads Confirm where the Drop was, clicks it and
//! sees the job dropped. It accepts
//! the recovery and reads `0 / 3` with the plates aboard, hovers its station
//! mark and reads `Hand in at SHOP`, docks at the spar, takes one Hull plate
//! through the Inventory tab's row and Confirm, and reads `1 / 3` with no
//! claim away from SHOP. With `NOVA_CAPTURE=1` it shoots
//! `jobs-phosphor.png`, `jobs-hardware.png`, `jobs-rescue-done-*.png` and,
//! in both themes, `jobs-icons-accept-*.png`, `jobs-icons-disabled-*.png`,
//! `jobs-icons-ask-*.png`, `recover-count-before-*.png`,
//! `jobs-handin-hover-*.png` and `recover-count-after-*.png`, then exits.

#[path = "shared/docking_pair.rs"]
mod docking_pair;
#[path = "../screenshots/shared/kit.rs"]
mod kit;
#[path = "shared/open_world_stage.rs"]
mod open_world_stage;
#[path = "shared/ships_stations_void.rs"]
mod ships_stations_void;
#[path = "shared/station_void.rs"]
mod station_void;

use bevy::prelude::*;
use clap::Parser;
use nova_protocol::prelude::*;
use ships_stations_void::{body_id, staged, Staging, VoidExtras, HOME_ID, SHOP_ID};

#[derive(Parser)]
#[command(name = "jobs_sandbox")]
#[command(version = "1.0.0")]
#[command(
    about = "The Jobs pane by hand: a board, two held jobs and a role goal",
    long_about = None
)]
struct Cli;

/// The Hull plate the held procurement asks for.
const PROCURE_COUNT: u32 = 10;
/// The Hull plate the hold carries for it.
const PROCURE_HAVE: u32 = 4;
/// The Hull plate HOME's chart entry lists in stock.
const HOME_HULL_PLATE: u32 = 12;
/// The scenario id of the derelict SHOP's recovery names.
const WRECK_ID: &str = "jobs_wreck";
/// Where the derelict drifts, clear of SHOP's collar and its workers.
const WRECK_AT: Meters3 = Meters3::new(0.0, 400.0, 400.0);
/// The Hull plate the recovery asks for, all of it aboard the derelict.
const RECOVER_COUNT: u32 = 3;

/// Whether the jobs fixture landed.
#[derive(Resource, Default, Debug)]
struct JobsStaging {
    landed: bool,
}

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new()
        .with_game_plugins(ships_stations_void::plugin)
        .build();
    app.init_resource::<JobsStaging>();
    app.insert_resource(VoidExtras(vec![wreck()]));
    // The void brings its own game plugins, so not the open world's: the
    // recovery counts its takes off the wreck through the same observer.
    app.add_observer(nova_protocol::nova_world_base::prelude::count_recover_transfers);
    app.add_systems(Update, stage_the_jobs.run_if(in_state(GameStates::Playing)));
    if std::env::var_os("NOVA_AUTOPILOT").is_none() {
        app.add_plugins(
            nova_protocol::nova_debug::diagnostics::DiagnosticsHintPlugin::new(
                "Tab, then Jobs: SHOP's board, two held jobs and the role goal.",
            ),
        );
    } else {
        app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
            bevy::ecs::error::panic,
        ));
        app.add_systems(
            Startup,
            nova_protocol::nova_debug::harness::force_capture_resolution,
        );
    }
    app.add_plugins(smoke::script());
    app.run()
}

/// The derelict of SHOP's recovery: a lootable spar with its port, nobody
/// at the helm, the asked Hull plate in its hold.
fn wreck() -> ScenarioObjectConfig {
    ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: WRECK_ID.to_string(),
            name: "Drifting spar".to_string(),
            position: WRECK_AT,
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
            controller: SpaceshipController::None,
            look: ShipLook::styled("base/industrial"),
            design: ShipDesignSource::Inline(docking_pair::spar()),
            allegiance: Some(Allegiance::Neutral),
            inventory: station_void::stock(&[("base/HullPlate", RECOVER_COUNT)]),
            lootable: true,
            ..default()
        }),
    }
}

/// A job of `kind` posted in `slot` of `station`'s board, posting
/// `posting`, with a three-term reward.
fn job(station: &str, slot: u32, posting: u32, kind: JobType, reward: JobReward) -> Job {
    Job {
        job_id: None,
        item_ask_cr: 0,
        target_sections: 0,
        id: JobId::slot(body_id(station), slot, posting),
        kind,
        target: body_id(station),
        leg_m: 0,
        threat: 0,
        reward,
    }
}

/// A reward of `base_cr` and `goods_cr`.
fn reward(base_cr: u32, goods_cr: u32) -> JobReward {
    JobReward {
        base_cr,
        goods_cr,
        range_cr: 0,
        threat_cr: 0,
    }
}

/// Once the player is docked at SHOP: chart both stations, post SHOP's
/// board, hold the two jobs and set the goal.
fn stage_the_jobs(world: &mut World) {
    let docked = world
        .get_resource::<Staging>()
        .is_some_and(|staging| staging.docked);
    if !docked || world.resource::<JobsStaging>().landed {
        return;
    }
    let wreck =
        staged(world, WRECK_ID).filter(|wreck| world.get::<ShipInventory>(*wreck).is_some());
    let (Some(shop), Some(player), Some(wreck)) = (
        station_void::station_root(world, SHOP_ID),
        station_void::player_root(world),
        wreck,
    ) else {
        return;
    };
    world.resource_mut::<JobsStaging>().landed = true;
    // The recovery counts what is taken off the body wearing its wreck id.
    world.entity_mut(wreck).insert(body_id(WRECK_ID));
    let now = world.resource::<WorldClock>().play_seconds;
    let items = world.resource::<GameItems>().clone();
    let plate = ItemDesignId::from("base/HullPlate");

    if !world.contains_resource::<Chart>() {
        world.init_resource::<Chart>();
    }
    {
        let mut chart = world.resource_mut::<Chart>();
        chart.visit(SectorCoord::ORIGIN, Vec::new(), 0, now);
        for (id, name, stock) in [
            (SHOP_ID, "SHOP", Vec::new()),
            (HOME_ID, "HOME", vec![(plate.clone(), HOME_HULL_PLATE)]),
        ] {
            chart.record_station(
                &body_id(id),
                false,
                id == HOME_ID,
                None,
                StationSummary {
                    name: name.to_string(),
                    stock,
                    stored: Vec::new(),
                },
                now,
            );
        }
    }

    // Slot 0's first posting is the held procurement; the board shows the
    // slot's second posting in its place.
    let procure = job(
        SHOP_ID,
        0,
        0,
        JobType::Delivery {
            item: plate.clone(),
            count: PROCURE_COUNT,
        },
        reward(400, 800),
    );
    let rations = job(
        SHOP_ID,
        0,
        1,
        JobType::Delivery {
            item: "base/Rations".into(),
            count: 20,
        },
        reward(150, 120),
    );
    let escort = job(
        SHOP_ID,
        1,
        0,
        JobType::Escort {
            hauler: body_id("jobs_hauler"),
            cargo_cr: 1_200,
            raiders: 2,
        },
        JobReward {
            base_cr: 250,
            goods_cr: 300,
            range_cr: 360,
            threat_cr: 1_200,
        },
    );
    let recover = job(
        SHOP_ID,
        2,
        0,
        JobType::Salvage {
            wreck: body_id(WRECK_ID),
            wreck_name: "Drifting spar".to_string(),
            item: plate.clone(),
            count: RECOVER_COUNT,
        },
        reward(300, 240),
    );
    let rescue = job(
        HOME_ID,
        0,
        0,
        JobType::Distress {
            caller: body_id("jobs_caller"),
        },
        reward(600, 0),
    );
    {
        let mut postings = world.resource_mut::<JobPostings>();
        postings.post(vec![procure.clone(), escort.clone(), recover.clone()], now);
        postings.post(vec![rations.clone()], now);
    }
    world
        .entity_mut(shop)
        .insert(JobBoard(vec![rations, escort, recover]));
    {
        let mut jobs = world.resource_mut::<Jobs>();
        jobs.accept(procure);
        jobs.accept(rescue.clone());
        jobs.mark_done(&rescue.id);
    }
    if let Some(mut hold) = world.get_mut::<ShipInventory>(player) {
        hold.add(&items, &plate, PROCURE_HAVE);
    }

    world.insert_resource(GoalProgress {
        role: "Industrial".to_string(),
        title: "Build an industry".to_string(),
        steps: vec![
            GoalStep {
                id: "ore".into(),
                line: GoalLine::new("Ore deliveries", 3, 3),
                reward_cr: 2_000,
            },
            GoalStep {
                id: "cargo_runs".into(),
                line: GoalLine::new("Cargo runs", 1, 3),
                reward_cr: 4_000,
            },
            GoalStep {
                id: "station".into(),
                line: GoalLine::new("Stations owned", 0, 1),
                reward_cr: 10_000,
            },
        ],
    });
    world.insert_resource(GoalRecord {
        paid: vec![GoalPaidStep {
            step: "ore".into(),
            at: now,
        }],
        hulls_taken: 0,
    });
    info!("jobs_sandbox: the board, the held jobs and the goal are staged");
}

mod smoke {
    use std::sync::Arc;

    use nova_protocol::{
        nova_debug::harness::{shoot, AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS},
        nova_interface::{jobs::prelude::*, pane::InterfacePaneType},
    };
    use nova_ui::{
        prelude::{BlockCount, Selected, StateChipLabel, Tooltip, TooltipPanel},
        theme::{SelectedUiTheme, HARDWARE_THEME_ID, PHOSPHOR_THEME_ID},
    };

    use super::*;

    /// Seconds the walk gives the void to load, land and dock.
    const LOAD_SECS: f32 = 240.0;
    /// Seconds one UI beat gets.
    const BEAT_SECS: f32 = 120.0;
    /// Frames a pane gets to settle before its check and its shot.
    const SETTLE_FRAMES: u32 = 20;
    /// Frames a theme switch gets to repaint.
    const THEME_FRAMES: u32 = 30;

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    /// The entity named `name`.
    fn named(world: &mut World, name: &str) -> Option<Entity> {
        let mut query = world.query::<(Entity, &Name)>();
        query
            .iter(world)
            .find(|(_, each)| each.as_str() == name)
            .map(|(entity, _)| entity)
    }

    /// The names of every node named with `prefix`, in tree order.
    fn rows_named(world: &mut World, prefix: &str) -> Vec<String> {
        let mut roots = world.query_filtered::<Entity, (With<Node>, Without<ChildOf>)>();
        let mut stack: Vec<Entity> = roots.iter(world).collect();
        stack.reverse();
        let mut out = Vec::new();
        while let Some(entity) = stack.pop() {
            if let Some(name) = world.get::<Name>(entity) {
                if name.as_str().starts_with(prefix) {
                    out.push(name.to_string());
                }
            }
            if let Some(children) = world.get::<Children>(entity) {
                stack.extend(children.iter().rev());
            }
        }
        out
    }

    /// The texts and spans under the node named `name`, in tree order.
    fn texts_under(world: &mut World, name: &str) -> Vec<String> {
        let Some(root) = named(world, name) else {
            return Vec::new();
        };
        let mut stack = vec![root];
        let mut out = Vec::new();
        while let Some(entity) = stack.pop() {
            if let Some(text) = world.get::<Text>(entity) {
                out.push(text.0.clone());
            }
            if let Some(span) = world.get::<TextSpan>(entity) {
                out.push(span.0.clone());
            }
            if let Some(children) = world.get::<Children>(entity) {
                stack.extend(children.iter().rev());
            }
        }
        out
    }

    /// The `StateChip` words under the node named `name`.
    fn chips_under(world: &mut World, name: &str) -> Vec<String> {
        let Some(root) = named(world, name) else {
            return Vec::new();
        };
        let mut stack = vec![root];
        let mut out = Vec::new();
        while let Some(entity) = stack.pop() {
            if world.get::<StateChipLabel>(entity).is_some() {
                if let Some(text) = world.get::<Text>(entity) {
                    out.push(text.0.clone());
                }
            }
            if let Some(children) = world.get::<Children>(entity) {
                stack.extend(children.iter().rev());
            }
        }
        out
    }

    /// The names of the nodes under the node named `name`.
    fn names_under(world: &mut World, name: &str) -> Vec<String> {
        let Some(root) = named(world, name) else {
            return Vec::new();
        };
        let mut stack = vec![root];
        let mut out = Vec::new();
        while let Some(entity) = stack.pop() {
            if let Some(name) = world.get::<Name>(entity) {
                out.push(name.to_string());
            }
            if let Some(children) = world.get::<Children>(entity) {
                stack.extend(children.iter());
            }
        }
        out
    }

    /// The text of the hover hint the icon named `name` shows now: its
    /// tooltip panel displayed, else `None`.
    fn shown_hint(world: &World, name: &str) -> Option<String> {
        let mut query = world.try_query::<(Entity, &Name)>()?;
        let icon = query
            .iter(world)
            .find(|(_, each)| each.as_str() == name)
            .map(|(entity, _)| entity)?;
        let panel = world
            .get::<Children>(icon)?
            .iter()
            .find(|child| world.get::<TooltipPanel>(*child).is_some())?;
        if world.get::<Node>(panel)?.display == Display::None {
            return None;
        }
        let text = world.get::<Children>(panel)?.iter().next()?;
        world.get::<Text>(text).map(|text| text.0.clone())
    }

    /// Whether the icon named `name` is disabled.
    fn disabled(world: &World, name: &str) -> bool {
        world
            .try_query::<(&Name, Has<bevy::ui::InteractionDisabled>)>()
            .is_some_and(|mut query| {
                query
                    .iter(world)
                    .any(|(each, disabled)| each.as_str() == name && disabled)
            })
    }

    /// Hold the pointer on the icon named `name` until its hover reads
    /// `hint`, or shows no panel for `None`, and its disabled state is
    /// `dead`, then log the pass.
    fn hover_reads(
        script: AutopilotPlugin<GameStates>,
        label: &'static str,
        name: String,
        hint: Option<&'static str>,
        dead: bool,
    ) -> AutopilotPlugin<GameStates> {
        let aim = name.clone();
        let read = name.clone();
        script
            .step(format!("jobs sandbox: hover {label}"))
            .each(move |world: &mut World, _, _| keep_hovering_named(aim.clone())(world))
            .until(and(
                and(
                    pointer_over_node(name.clone()),
                    when(move |world| {
                        shown_hint(world, &read).as_deref() == hint
                            && disabled(world, &read) == dead
                    }),
                ),
                frames(SETTLE_FRAMES),
            ))
            .diagnose(move |world| {
                format!(
                    "{name}: hint {:?}, disabled {}",
                    shown_hint(world, &name),
                    disabled(world, &name)
                )
            })
            .deadline(BEAT_SECS)
            .add()
            .step(format!("jobs sandbox: {label} read"))
            .on_enter(move |_: &mut World| {
                info!("jobs_sandbox: PASS {label} reads {hint:?}, disabled {dead}");
            })
            .until(frames(1))
            .add()
    }

    /// The held Rations job: the board's slot 0, second posting.
    fn rations() -> JobId {
        JobId::slot(body_id(SHOP_ID), 0, 1)
    }

    /// The verb named `name` stands laid out, and whether it is live. A
    /// hidden verb keeps its node but no rect.
    fn verb(world: &mut World, name: &str) -> Option<bool> {
        ui_node_rect(world, name)?;
        let entity = named(world, name)?;
        Some(world.get::<bevy::ui::InteractionDisabled>(entity).is_none())
    }

    /// The row named `name` is the one picked row.
    fn picked(name: String) -> Arc<Predicate> {
        when(move |world| {
            world
                .try_query_filtered::<&Name, With<Selected>>()
                .is_some_and(|mut rows| {
                    let rows: Vec<_> = rows
                        .iter(world)
                        .filter(|row| {
                            [
                                JOBS_AVAILABLE_ROW_PREFIX,
                                JOBS_ASSIGNED_ROW_PREFIX,
                                JOBS_GOAL_STEP_PREFIX,
                            ]
                            .iter()
                            .any(|prefix| row.as_str().starts_with(prefix))
                        })
                        .collect();
                    rows.len() == 1 && rows[0].as_str() == name
                })
        })
    }

    fn assigned(index: usize) -> String {
        format!("{JOBS_ASSIGNED_ROW_PREFIX}{index}")
    }

    /// The three sections: SHOP's three offers, the two held jobs, three
    /// goal steps under the role; Goal stands apart, under Assigned.
    fn assert_the_sections(world: &mut World) {
        assert_eq!(
            rows_named(world, JOBS_AVAILABLE_ROW_PREFIX).len(),
            3,
            "jobs_sandbox: Available lists SHOP's three offers"
        );
        assert_eq!(
            rows_named(world, JOBS_ASSIGNED_ROW_PREFIX),
            [assigned(0), assigned(1)],
            "jobs_sandbox: Assigned lists the two held jobs"
        );
        assert_eq!(
            rows_named(world, JOBS_GOAL_STEP_PREFIX).len(),
            3,
            "jobs_sandbox: Goal lists three steps"
        );
        let (Some(held), Some(goal)) = (
            ui_node_rect(world, JOBS_ASSIGNED),
            ui_node_rect(world, JOBS_GOAL),
        ) else {
            panic!("jobs_sandbox: Assigned and Goal are laid out");
        };
        assert!(
            held.max.y <= goal.min.y + 0.5,
            "jobs_sandbox: Goal is its own section under Assigned: {held:?} over {goal:?}"
        );
        let available = texts_under(world, JOBS_AVAILABLE);
        for word in ["Available", "Board", "SHOP", "Time left"] {
            assert!(
                available.iter().any(|text| text.eq_ignore_ascii_case(word)),
                "jobs_sandbox: Available reads {word}: {available:?}"
            );
        }
        let plate = texts_under(world, &assigned(0));
        assert!(
            plate.iter().any(|text| text == "4 / 10"),
            "jobs_sandbox: the Hull plate run reads 4 / 10: {plate:?}"
        );
        assert!(chips_under(world, &assigned(0)).is_empty());
        for (row, hint) in [(0, "Hand in at SHOP"), (1, "Hand in at HOME")] {
            let mark = format!("{JOB_HAND_IN_AT_PREFIX}{row}");
            let read = named(world, &mark)
                .and_then(|mark| world.get::<Tooltip>(mark))
                .map(|hint| hint.0.clone());
            assert_eq!(read.as_deref(), Some(hint), "jobs_sandbox: {mark}'s hover");
        }
        assert_eq!(
            chips_under(world, &assigned(1)),
            ["Done"],
            "jobs_sandbox: the done rescue reads Done in its row away from HOME"
        );
        let goal = texts_under(world, JOBS_GOAL);
        for word in [
            "Build an industry",
            "Goal",
            "Step",
            "Progress",
            "Reward",
            "GOAL-2",
        ] {
            assert!(
                goal.iter().any(|text| text.eq_ignore_ascii_case(word)),
                "jobs_sandbox: Goal reads {word}: {goal:?}"
            );
        }
        for word in ["Role", "Industrial"] {
            assert!(
                !goal.iter().any(|text| text.eq_ignore_ascii_case(word)),
                "jobs_sandbox: Goal reads no {word}: {goal:?}"
            );
        }
        assert!(
            goal.iter().any(|text| text.starts_with("Paid ")),
            "jobs_sandbox: the paid step reads when: {goal:?}"
        );
        // Each section head is its title with no count: the head row's
        // BlockCount reads empty.
        for section in [JOBS_AVAILABLE, JOBS_ASSIGNED, JOBS_GOAL] {
            let head = named(world, section)
                .and_then(|root| world.get::<Children>(root)?.first().copied())
                .unwrap_or_else(|| panic!("jobs_sandbox: {section} has a head"));
            let counts: Vec<String> = world
                .get::<Children>(head)
                .into_iter()
                .flat_map(|cells| cells.iter())
                .filter(|cell| world.get::<BlockCount>(*cell).is_some())
                .filter_map(|cell| world.get::<Text>(cell).map(|text| text.0.clone()))
                .collect();
            assert_eq!(
                counts,
                [String::new()],
                "jobs_sandbox: {section}'s head reads no count"
            );
        }
        info!(
            "jobs_sandbox: PASS Available, Assigned and Goal stand as three sections; the done \
             rescue reads Done away from its hand-in"
        );
    }

    /// The Hull plate run's row: short, its Progress hover lists where to
    /// get Hull plate, its station mark live and no claim, its Drop live.
    fn assert_the_plate_row(world: &mut World) {
        let root = named(world, &assigned(0)).expect("jobs_sandbox: the run's row stands");
        let mut stack = vec![root];
        let mut hovers = Vec::new();
        while let Some(entity) = stack.pop() {
            hovers.extend(world.get::<Tooltip>(entity).map(|hint| hint.0.clone()));
            stack.extend(world.get::<Children>(entity).into_iter().flatten());
        }
        let source = format!("HOME sells {HOME_HULL_PLATE}");
        assert!(
            hovers
                .iter()
                .any(|hint| hint.lines().any(|line| line == source)),
            "jobs_sandbox: the run's Progress hover reads {source}: {hovers:?}"
        );
        assert!(
            named(world, &format!("{JOB_HAND_IN_PREFIX}0")).is_none(),
            "short: the run has no claim"
        );
        let mark = format!("{JOB_HAND_IN_AT_PREFIX}0");
        assert_eq!(verb(world, &mark), Some(true), "the station mark is live");
        assert!(
            names_under(world, &assigned(0)).contains(&mark),
            "jobs_sandbox: the station mark stands in the run's row"
        );
        let drop = format!("{JOB_DROP_PREFIX}0");
        assert_eq!(verb(world, &drop), Some(true), "the run's row Drop is live");
        assert!(
            names_under(world, &assigned(0)).contains(&drop),
            "jobs_sandbox: Drop stands in the run's row"
        );
        info!("jobs_sandbox: PASS the Hull plate run's row lists sources and its verbs");
    }

    /// The rescue's row: Done, HOME's station mark and no claim away from
    /// HOME.
    fn assert_the_rescue_row(world: &mut World) {
        assert_eq!(chips_under(world, &assigned(1)), ["Done"]);
        assert!(
            named(world, &format!("{JOB_HAND_IN_PREFIX}1")).is_none(),
            "away from HOME the rescue's row shows no claim"
        );
        assert_eq!(
            verb(world, &format!("{JOB_HAND_IN_AT_PREFIX}1")),
            Some(true),
            "the rescue's row marks its hand-in station"
        );
        info!("jobs_sandbox: PASS the done rescue's row reads Done and HOME, with no claim");
    }

    fn theme(id: &'static str) -> impl Fn(&mut World) {
        move |world: &mut World| {
            world.resource_mut::<SelectedUiTheme>().0 = id.to_string();
        }
    }

    /// Shoot `phosphor`, switch to Hardware, shoot `hardware`, switch back.
    fn shoot_both(
        script: AutopilotPlugin<GameStates>,
        phosphor: &'static str,
        hardware: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        script
            .step(format!("jobs sandbox: shoot {phosphor}"))
            .on_enter(move |world: &mut World| shoot(world, phosphor))
            .until(shot_written(phosphor))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step("jobs sandbox: switch to the Hardware theme")
            .on_enter(theme(HARDWARE_THEME_ID))
            .until(frames(THEME_FRAMES))
            .add()
            .step(format!("jobs sandbox: shoot {hardware}"))
            .on_enter(move |world: &mut World| shoot(world, hardware))
            .until(shot_written(hardware))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step("jobs sandbox: switch back to the Phosphor theme")
            .on_enter(theme(PHOSPHOR_THEME_ID))
            .until(frames(THEME_FRAMES))
            .add()
    }

    /// The smoke walk. Inert unless `NOVA_AUTOPILOT` is set.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        let script = AutopilotPlugin::<GameStates>::new();
        if std::env::var_os("NOVA_AUTOPILOT").is_none() {
            return script;
        }
        let script = script
            .step("jobs sandbox: load the void, dock and stage the jobs")
            .enter(GameStates::Loading)
            .until(when(|world| {
                world
                    .get_resource::<JobsStaging>()
                    .is_some_and(|staging| staging.landed)
            }))
            .diagnose(|world| format!("{:?}", world.get_resource::<Staging>()))
            .deadline(LOAD_SECS)
            .add()
            .step("jobs sandbox: open the Jobs tab")
            .on_enter(|world: &mut World| station_void::open_pane(world, InterfacePaneType::Jobs))
            .until(and(ui_node_present(JOBS_GOAL), frames(SETTLE_FRAMES)))
            .deadline(BEAT_SECS)
            .add()
            .click_named(
                "jobs sandbox: pick the Hull plate run",
                &assigned(0),
                picked(assigned(0)),
                BEAT_SECS,
            )
            .step("jobs sandbox: settle the Hull plate run")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("jobs sandbox: check the sections and the Hull plate run")
            .on_enter(|world: &mut World| {
                assert_the_sections(world);
                assert_the_plate_row(world);
            })
            .until(frames(1))
            .add()
            .click_named(
                "jobs sandbox: Drop asks",
                &format!("{JOB_DROP_PREFIX}0"),
                and(
                    ui_node_present(JOB_ASK_CONFIRM),
                    ui_node_present(JOB_ASK_BACK),
                ),
                BEAT_SECS,
            )
            .click_named(
                "jobs sandbox: Back keeps the job",
                JOB_ASK_BACK,
                and(
                    ui_node_present(format!("{JOB_DROP_PREFIX}0")),
                    when(|world| world.resource::<Jobs>().held().len() == 2),
                ),
                BEAT_SECS,
            )
            .step("jobs sandbox: the ask passed")
            .on_enter(|_: &mut World| {
                info!("jobs_sandbox: PASS Drop asks first and Back keeps the job");
            })
            .until(frames(SETTLE_FRAMES))
            .add();
        let script = shoot_both(script, "jobs-phosphor.png", "jobs-hardware.png")
            .click_named(
                "jobs sandbox: pick the done rescue",
                &assigned(1),
                and(picked(assigned(1)), frames(SETTLE_FRAMES)),
                BEAT_SECS,
            )
            .step("jobs sandbox: check the rescue")
            .on_enter(assert_the_rescue_row)
            .until(frames(1))
            .add();
        let script = shoot_both(
            script,
            "jobs-rescue-done-phosphor.png",
            "jobs-rescue-done-hardware.png",
        )
        .click_named(
            "jobs sandbox: pick the current goal step",
            &format!("{JOBS_GOAL_STEP_PREFIX}1"),
            picked(format!("{JOBS_GOAL_STEP_PREFIX}1")),
            BEAT_SECS,
        )
        .step("jobs sandbox: the current step's claim waits on its count")
        .on_enter(|world: &mut World| {
            assert!(
                named(world, GOAL_HAND_IN).is_none(),
                "jobs_sandbox: a short current step has no claim"
            );
            info!("jobs_sandbox: PASS the current goal step has no claim, short for now");
        })
        .until(frames(1))
        .add();
        recover_count(row_icons(script))
    }

    /// The Hull plate in the player's hold.
    fn plates_aboard(world: &World) -> u32 {
        world
            .try_query_filtered::<&ShipInventory, With<PlayerSpaceshipMarker>>()
            .and_then(|mut holds| holds.iter(world).next().cloned())
            .map_or(0, |hold| hold.count(&"base/HullPlate".into()))
    }

    /// SHOP's recovery: slot 2's first posting.
    fn recovery() -> JobId {
        JobId::slot(body_id(SHOP_ID), 2, 0)
    }

    /// The player is docked with the derelict.
    fn docked_at_the_wreck(world: &World) -> bool {
        let Some(wreck) = staged(world, WRECK_ID) else {
            return false;
        };
        world
            .try_query_filtered::<&DockedShip, With<PlayerSpaceshipMarker>>()
            .and_then(|mut docked| docked.iter(world).next().map(|docked| docked.connection))
            .and_then(|connection| world.get::<DockingConnection>(connection))
            .is_some_and(|connection| {
                connection.first_ship == wreck || connection.second_ship == wreck
            })
    }

    /// The recovery's count through the pointer: accept it with the Hull
    /// plate the run left in the hold and read `0 / 3`; hover its row's
    /// station mark and read SHOP; dock at the derelict, take one plate
    /// off it on the Inventory tab and read `1 / 3`.
    fn recover_count(script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
        // The Rations were dropped: the Escort and the recovery are the two
        // offers left; held, the recovery is the third Assigned row.
        let accept = format!("{JOB_ACCEPT_PREFIX}1");
        let row = assigned(2);
        let hand_in = format!("{JOB_HAND_IN_PREFIX}2");
        let hand_in_at = format!("{JOB_HAND_IN_AT_PREFIX}2");
        let read_row = row.clone();
        let script = script
            .step("jobs sandbox: the second offer is the recovery")
            .on_enter(|world: &mut World| {
                let offer = texts_under(world, &format!("{JOBS_AVAILABLE_ROW_PREFIX}1"));
                assert!(
                    offer
                        .iter()
                        .any(|text| text == "Recover 3 Hull plate from Drifting spar"),
                    "jobs_sandbox: the second offer is the recovery: {offer:?}"
                );
            })
            .until(frames(1))
            .add()
            .click_named(
                "jobs sandbox: accept the recovery",
                &accept,
                when(|world| world.resource::<Jobs>().holds(&recovery())),
                BEAT_SECS,
            )
            .step("jobs sandbox: the recovery reads 0 / 3 with the plates aboard")
            .until(and(
                when(move |world| {
                    world
                        .try_query::<&Text>()
                        .is_some_and(|mut texts| texts.iter(world).any(|text| text.0 == "0 / 3"))
                        && ui_node_present(read_row.clone())(world)
                }),
                frames(SETTLE_FRAMES),
            ))
            .deadline(BEAT_SECS)
            .add()
            .step("jobs sandbox: check the recovery before the take")
            .on_enter(move |world: &mut World| {
                let held = plates_aboard(world);
                assert!(
                    held >= RECOVER_COUNT,
                    "jobs_sandbox: the hold carries {held} Hull plate, enough for the count"
                );
                let texts = texts_under(world, &assigned(2));
                assert!(
                    texts.iter().any(|text| text == "0 / 3"),
                    "jobs_sandbox: the recovery counts none of the {held} plates aboard: {texts:?}"
                );
                assert!(
                    named(world, &format!("{JOB_HAND_IN_PREFIX}2")).is_none(),
                    "jobs_sandbox: the short recovery has no claim"
                );
                info!("jobs_sandbox: PASS the recovery reads 0 / 3 with {held} Hull plate aboard");
            })
            .until(frames(1))
            .add();
        let script = shoot_both(
            script,
            "recover-count-before-phosphor.png",
            "recover-count-before-hardware.png",
        );
        // Short and not done, its verb box is the mark of SHOP.
        let script = hover_reads(
            script,
            "the recovery's station mark",
            hand_in_at.clone(),
            Some("Hand in at SHOP"),
            false,
        );
        let script = shoot_both(
            script,
            "jobs-handin-hover-phosphor.png",
            "jobs-handin-hover-hardware.png",
        )
        .step("jobs sandbox: undock from SHOP")
        .on_enter(|world: &mut World| {
            if let Some(player) = station_void::player_root(world) {
                world.trigger(DockingReleaseRequest { entity: player });
            }
        })
        .until(and(
            when(|world| {
                world
                    .try_query_filtered::<(), (With<PlayerSpaceshipMarker>, With<DockedShip>)>()
                    .is_some_and(|mut docked| docked.iter(world).next().is_none())
            }),
            frames(SETTLE_FRAMES),
        ))
        .deadline(BEAT_SECS)
        .add()
        .step("jobs sandbox: dock at the derelict")
        .each(|world, _, _| {
            if docked_at_the_wreck(world) {
                return;
            }
            let (Some(player), Some(wreck)) =
                (station_void::player_root(world), staged(world, WRECK_ID))
            else {
                return;
            };
            open_world_stage::berth_and_dock(world, player, wreck);
        })
        .until(and(when(docked_at_the_wreck), frames(SETTLE_FRAMES)))
        .deadline(LOAD_SECS)
        .add()
        .step("jobs sandbox: open the Inventory tab at the derelict")
        .on_enter(|world: &mut World| {
            station_void::open_pane(world, InterfacePaneType::Inventory);
        })
        .until(and(
            ui_node_present("InventoryRowPartnerbase/HullPlate"),
            frames(SETTLE_FRAMES),
        ))
        .deadline(BEAT_SECS)
        .add()
        .click_named(
            "jobs sandbox: pick the derelict's Hull plate",
            "InventoryRowPartnerbase/HullPlate",
            and(
                ui_node_present("InventoryDraftConfirm"),
                frames(SETTLE_FRAMES),
            ),
            BEAT_SECS,
        )
        .step("jobs sandbox: note the hold before the take")
        .on_enter(|world: &mut World| {
            let held = plates_aboard(world);
            world.insert_resource(PlatesBefore(held));
        })
        .until(frames(1))
        .add()
        .click_named(
            "jobs sandbox: take one Hull plate",
            "InventoryDraftConfirm",
            frames(1),
            BEAT_SECS,
        )
        .step("jobs sandbox: the take moved one plate and the recovery counts it")
        .until(when(|world| {
            plates_aboard(world) == world.resource::<PlatesBefore>().0 + 1
                && world.resource::<Jobs>().taken(&recovery()) == 1
        }))
        .diagnose(|world| {
            let verb = world
                .try_query::<(&Name, Has<bevy::ui::InteractionDisabled>)>()
                .and_then(|mut query| {
                    query
                        .iter(world)
                        .find(|(name, _)| name.as_str() == "InventoryDraftConfirm")
                        .map(|(_, disabled)| disabled)
                });
            format!(
                "plates aboard {} (before {}), taken {}, verb disabled {verb:?}",
                plates_aboard(world),
                world.resource::<PlatesBefore>().0,
                world.resource::<Jobs>().taken(&recovery())
            )
        })
        .deadline(BEAT_SECS)
        .add()
        .step("jobs sandbox: back to the Jobs tab")
        .on_enter(|world: &mut World| station_void::open_pane(world, InterfacePaneType::Jobs))
        .until(and(
            when(move |world| {
                world
                    .try_query::<&Text>()
                    .is_some_and(|mut texts| texts.iter(world).any(|text| text.0 == "1 / 3"))
                    && ui_node_present(row.clone())(world)
            }),
            frames(SETTLE_FRAMES),
        ))
        .deadline(BEAT_SECS)
        .add()
        .step("jobs sandbox: check the recovery after the take")
        .on_enter(move |world: &mut World| {
            let held = plates_aboard(world);
            let texts = texts_under(world, &assigned(2));
            assert!(
                texts.iter().any(|text| text == "1 / 3"),
                "jobs_sandbox: the recovery counts the one plate taken: {texts:?}"
            );
            info!("jobs_sandbox: PASS one plate taken off the derelict reads 1 / 3, {held} aboard");
            // The recovery hands in at SHOP: docked at the spar its row
            // has no claim, only SHOP's mark.
            assert!(
                named(world, &hand_in).is_none() && verb(world, &hand_in_at) == Some(true),
                "jobs_sandbox: the recovery has no claim away from SHOP"
            );
            info!("jobs_sandbox: PASS the recovery marks SHOP with no claim at the spar");
        })
        .until(frames(1))
        .add();
        shoot_both(
            script,
            "recover-count-after-phosphor.png",
            "recover-count-after-hardware.png",
        )
    }

    /// The Hull plate aboard before the take.
    #[derive(Resource)]
    struct PlatesBefore(u32);

    /// Where the Rations Drop stood before its press.
    #[derive(Resource)]
    struct DropRect(Rect);

    /// The row icons through the pointer: the Rations and Escort Accept
    /// hovers, the Rations accept, the Escort's paid Drop and the Rations
    /// Drop hovers, then the Rations drop through its ask.
    fn row_icons(script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
        let accept = |row: usize| format!("{JOB_ACCEPT_PREFIX}{row}");
        let script = hover_reads(script, "the Rations Accept", accept(0), None, false);
        let script = shoot_both(
            script,
            "jobs-icons-accept-phosphor.png",
            "jobs-icons-accept-hardware.png",
        );
        let script = hover_reads(
            script,
            "the Escort's disabled Accept",
            accept(1),
            Some("Needs a weapon section"),
            true,
        );
        let script = shoot_both(
            script,
            "jobs-icons-disabled-phosphor.png",
            "jobs-icons-disabled-hardware.png",
        )
        .click_named(
            "jobs sandbox: accept the Rations",
            &accept(0),
            when(|world| {
                world.resource::<Jobs>().holds(&rations())
                    && rows_named_ref(world, JOBS_ASSIGNED_ROW_PREFIX) == 3
                    && rows_named_ref(world, JOBS_AVAILABLE_ROW_PREFIX) == 2
            }),
            BEAT_SECS,
        )
        .step("jobs sandbox: the Rations moved to Assigned")
        .on_enter(|_: &mut World| {
            info!("jobs_sandbox: PASS the Rations Accept moved the job from Available to Assigned");
        })
        .until(frames(SETTLE_FRAMES))
        .add();
        // The Escort is now the first offer; the Rations the third held job.
        let script = hover_reads(
            script,
            "the Escort's paid Drop",
            format!("{JOB_REFRESH_PREFIX}0"),
            Some("Discard 100 cr"),
            false,
        );
        let drop = format!("{JOB_DROP_PREFIX}2");
        let script = hover_reads(
            script,
            "the Rations Drop",
            drop.clone(),
            Some("Discard"),
            false,
        );
        let aim = drop.clone();
        let script = script
            .step("jobs sandbox: note where the Rations Drop stands")
            .on_enter(move |world: &mut World| {
                let rect = ui_node_rect(world, &aim).expect("jobs_sandbox: the Drop stands");
                world.insert_resource(DropRect(rect));
            })
            .until(frames(1))
            .add();
        let script = script
            .click_named(
                "jobs sandbox: the Rations Drop asks",
                &drop,
                and(
                    ui_node_present(JOB_ASK_CONFIRM),
                    and(ui_node_present(JOB_ASK_BACK), frames(SETTLE_FRAMES)),
                ),
                BEAT_SECS,
            )
            .step("jobs sandbox: Confirm stands where the Drop was")
            .on_enter(|world: &mut World| {
                let confirm = ui_node_rect(world, JOB_ASK_CONFIRM);
                assert_eq!(
                    confirm,
                    Some(world.resource::<DropRect>().0),
                    "jobs_sandbox: a second press at the Drop confirms it"
                );
                assert!(
                    world.resource::<Jobs>().holds(&rations()),
                    "jobs_sandbox: the first press only asks"
                );
                info!("jobs_sandbox: PASS Confirm stands where the Drop was, the job still held");
            })
            .until(frames(1))
            .add();
        let script = hover_reads(
            script,
            "the ask's Confirm",
            JOB_ASK_CONFIRM.to_string(),
            Some("Discard"),
            false,
        );
        shoot_both(
            script,
            "jobs-icons-ask-phosphor.png",
            "jobs-icons-ask-hardware.png",
        )
        .click_named(
            "jobs sandbox: Confirm drops the Rations",
            JOB_ASK_CONFIRM,
            when(|world| {
                world.resource::<Jobs>().is_dropped(&rations())
                    && rows_named_ref(world, JOBS_ASSIGNED_ROW_PREFIX) == 2
            }),
            BEAT_SECS,
        )
        .step("jobs sandbox: the Rations dropped")
        .on_enter(|_: &mut World| {
            info!("jobs_sandbox: PASS the Rations Drop asked, and Confirm dropped the job");
        })
        .until(frames(1))
        .add()
    }

    /// How many nodes are named with `prefix`, read through a shared world.
    fn rows_named_ref(world: &World, prefix: &str) -> usize {
        world.try_query::<&Name>().map_or(0, |mut query| {
            query
                .iter(world)
                .filter(|name| name.as_str().starts_with(prefix))
                .count()
        })
    }
}
