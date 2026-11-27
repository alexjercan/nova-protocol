//! jobs_sandbox: the Jobs pane by hand, docked at SHOP with its board, two
//! held jobs and a role goal.
//!
//! The void is `shared/ships_stations_void.rs`'s base cast, whose module doc
//! lists its DISCLOSED FIXTURE STATE, with this example's jobs on top, landed
//! once the player docks at SHOP:
//!
//! - SHOP and HOME are on the chart with their names; HOME's chart entry
//!   lists [`HOME_HULL_PLATE`] Hull plate in stock. SHOP offers Jobs;
//! - SHOP's board posts three offers: Rations for SHOP, an Escort (the
//!   unarmed tender lacks the weapon it needs) and a recovery;
//! - the player holds a procurement of [`PROCURE_COUNT`] Hull plate for SHOP
//!   with [`PROCURE_HAVE`] in the hold, and a distress call (a rescue) that
//!   HOME posted, already done: the dock with its caller is staged as done
//!   ([`Jobs::mark_done`]), and it hands in at HOME, 4 km off;
//! - the role goal is set by hand, as `track_role_goal` derives it while a
//!   world streams: an Industrial's three steps, the first paid.
//!
//! What to try:
//!
//! 1. `Tab`, then the Jobs tab: Available lists SHOP's three offers, the
//!    Escort's Ship needs reads Weapon in red; Assigned lists the Hull plate
//!    run, its `4 / 10` red and `here` beside SHOP, and the rescue reading
//!    `Done` with HOME to hand in at; Goal lists three steps under the role;
//! 2. each offer row ends in a check, Accept, and an X, the paid Drop; each
//!    held row in an X, Drop. Hover one: it reads `Pays <reward> cr` or
//!    `Costs <fee> cr`. The Escort's check is disabled (no weapon) and
//!    still reads its reward. Drop asks: Confirm, the X lit red, and Back,
//!    in the X's place, keeps the job;
//! 3. pick a row: the detail panel reads it, with Show on map and Hand in at
//!    the foot. The Hull plate run lists where to get Hull plate; Hand in
//!    stands disabled while the hold is short;
//! 4. the rescue's detail reads `Done` and HOME: Hand in shows only once you
//!    dock at HOME.
//!
//! ```text
//! nix develop --command cargo run --example jobs_sandbox --features debug
//! ```
//!
//! No deadline ends the run unless `NOVA_AUTOPILOT=1` is set. Then a smoke
//! walk opens the Jobs tab, reads the three sections, picks the Hull plate
//! run and reads its detail, asks its row's Drop and backs out, picks the
//! done rescue and reads `Done` in its row and its detail with no Hand in,
//! picks the current goal step. Then, through the pointer, it hovers the
//! Rations Accept and reads its reward, hovers the Escort's disabled Accept
//! and reads its reward, clicks the Rations Accept and sees the job move to
//! Assigned, hovers the Escort's paid Drop and the Rations Drop and reads
//! their costs, clicks the Rations Drop, then Confirm, and sees it dropped.
//! With `NOVA_CAPTURE=1` it shoots `jobs-phosphor.png`, `jobs-hardware.png`,
//! `jobs-rescue-done-*.png` and, in both themes, `jobs-icons-accept-*.png`,
//! `jobs-icons-disabled-*.png` and `jobs-icons-ask-*.png`, then exits.

#[expect(dead_code, reason = "this example flies the tender and moors no spar")]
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
use ships_stations_void::{body_id, Staging, HOME_ID, SHOP_ID};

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

/// A job of `kind` posted in `slot` of `station`'s board, posting
/// `posting`, with a three-term reward.
fn job(station: &str, slot: u32, posting: u32, kind: JobType, reward: JobReward) -> Job {
    Job {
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
    let (Some(shop), Some(player)) = (
        station_void::station_root(world, SHOP_ID),
        station_void::player_root(world),
    ) else {
        return;
    };
    world.resource_mut::<JobsStaging>().landed = true;
    let now = world.resource::<WorldClock>().play_seconds;
    let items = world.resource::<GameItems>().clone();
    let plate = ItemDesignId::from(ItemRoleType::HullPlate);

    if !world.contains_resource::<Chart>() {
        world.init_resource::<Chart>();
    }
    {
        let mut chart = world.resource_mut::<Chart>();
        chart.visit(SectorCoord::ORIGIN, Vec::new(), now);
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
                    services: vec![StationServiceType::Jobs],
                    stock,
                    stored: Vec::new(),
                },
                now,
            );
        }
    }
    let mut services = world
        .get::<StationServices>(shop)
        .map_or_else(Vec::new, |services| services.0.clone());
    if !services.contains(&StationServiceType::Jobs) {
        services.push(StationServiceType::Jobs);
    }
    world.entity_mut(shop).insert(StationServices(services));

    // Slot 0's first posting is the held procurement; the board shows the
    // slot's second posting in its place.
    let procure = job(
        SHOP_ID,
        0,
        0,
        JobType::Procure {
            item: plate.clone(),
            count: PROCURE_COUNT,
        },
        reward(400, 800),
    );
    let rations = job(
        SHOP_ID,
        0,
        1,
        JobType::Procure {
            item: ItemRoleType::Rations.into(),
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
        JobType::Recover {
            wreck: body_id("jobs_wreck"),
            wreck_name: "Drifting tug".to_string(),
            item: ItemRoleType::SalvagedParts.into(),
            count: 6,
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
                line: GoalLine::new("Ore deliveries", 3, 3),
                reward_cr: 2_000,
            },
            GoalStep {
                line: GoalLine::new("Cargo runs", 1, 3),
                reward_cr: 4_000,
            },
            GoalStep {
                line: GoalLine::new("Stations owned", 0, 1),
                reward_cr: 10_000,
            },
        ],
    });
    world.insert_resource(GoalRecord {
        paid_at: vec![now],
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
        prelude::{Selected, StateChipLabel, TooltipPanel},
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
    /// `hint` and its disabled state is `dead`, then log the pass.
    fn hover_reads(
        script: AutopilotPlugin<GameStates>,
        label: &'static str,
        name: String,
        hint: &'static str,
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
                        shown_hint(world, &read).as_deref() == Some(hint)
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
                info!("jobs_sandbox: PASS {label} reads '{hint}', disabled {dead}");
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
        for word in [
            "Available",
            "Board",
            "SHOP",
            "Weapon",
            "Time left",
            "Ship needs",
        ] {
            assert!(
                available.iter().any(|text| text.eq_ignore_ascii_case(word)),
                "jobs_sandbox: Available reads {word}: {available:?}"
            );
        }
        let plate = texts_under(world, &assigned(0));
        for word in ["4 / 10", "SHOP", "here"] {
            assert!(
                plate.iter().any(|text| text.eq_ignore_ascii_case(word)),
                "jobs_sandbox: the Hull plate run reads {word}: {plate:?}"
            );
        }
        assert!(chips_under(world, &assigned(0)).is_empty());
        let rescue = texts_under(world, &assigned(1));
        assert!(
            rescue.iter().any(|text| text == "HOME") && !rescue.iter().any(|text| text == "here"),
            "jobs_sandbox: the rescue hands in at HOME, not here: {rescue:?}"
        );
        assert_eq!(
            chips_under(world, &assigned(1)),
            ["Done"],
            "jobs_sandbox: the done rescue reads Done in its row away from HOME"
        );
        let goal = texts_under(world, JOBS_GOAL);
        for word in ["Goal", "1 / 3", "Role", "Industrial", "GOAL-2", "Anywhere"] {
            assert!(
                goal.iter().any(|text| text.eq_ignore_ascii_case(word)),
                "jobs_sandbox: Goal reads {word}: {goal:?}"
            );
        }
        assert!(
            goal.iter().any(|text| text.starts_with("Paid ")),
            "jobs_sandbox: the paid step reads when: {goal:?}"
        );
        info!(
            "jobs_sandbox: PASS Available, Assigned and Goal stand as three sections; the done \
             rescue reads Done away from its hand-in"
        );
    }

    /// The Hull plate run's detail: short, where to get it, Hand in
    /// disabled, Show on map live, no Accept or Drop: Drop stands live in
    /// the run's row.
    fn assert_the_plate_detail(world: &mut World) {
        let detail = texts_under(world, JOBS_DETAIL);
        for word in [
            "Bring",
            "You have",
            "Hand in at",
            "Where to get it",
            "HOME sells",
        ] {
            assert!(
                detail.iter().any(|text| text.eq_ignore_ascii_case(word)),
                "jobs_sandbox: the detail reads {word}: {detail:?}"
            );
        }
        assert!(chips_under(world, JOBS_DETAIL).is_empty());
        assert_eq!(
            verb(world, JOB_HAND_IN),
            Some(false),
            "short: Hand in is disabled"
        );
        assert_eq!(verb(world, JOB_SHOW_ON_MAP), Some(true));
        let drop = format!("{JOB_DROP_PREFIX}0");
        assert_eq!(verb(world, &drop), Some(true), "the run's row Drop is live");
        assert!(
            names_under(world, &assigned(0)).contains(&drop),
            "jobs_sandbox: Drop stands in the run's row"
        );
        let in_detail = names_under(world, JOBS_DETAIL);
        assert!(
            !in_detail.iter().any(|name| {
                name.starts_with(JOB_ACCEPT_PREFIX) || name.starts_with(JOB_DROP_PREFIX)
            }),
            "jobs_sandbox: the detail holds no Accept or Drop: {in_detail:?}"
        );
        info!("jobs_sandbox: PASS the Hull plate run's detail lists sources and its verbs");
    }

    /// The rescue's detail: Done, HOME to hand in at, no Hand in away from
    /// HOME.
    fn assert_the_rescue_detail(world: &mut World) {
        assert_eq!(chips_under(world, JOBS_DETAIL), ["Done"]);
        let detail = texts_under(world, JOBS_DETAIL);
        assert!(
            detail.iter().any(|text| text == "HOME"),
            "jobs_sandbox: the rescue hands in at HOME: {detail:?}"
        );
        assert_eq!(
            verb(world, JOB_HAND_IN),
            None,
            "away from HOME the rescue shows no Hand in"
        );
        info!("jobs_sandbox: PASS the done rescue's detail reads Done and HOME, with no Hand in");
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
                and(picked(assigned(0)), ui_node_present(JOB_SHOW_ON_MAP)),
                BEAT_SECS,
            )
            .step("jobs sandbox: settle the Hull plate run")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("jobs sandbox: check the sections and the Hull plate run")
            .on_enter(|world: &mut World| {
                assert_the_sections(world);
                assert_the_plate_detail(world);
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
            .on_enter(assert_the_rescue_detail)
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
            and(
                picked(format!("{JOBS_GOAL_STEP_PREFIX}1")),
                ui_node_present(GOAL_HAND_IN),
            ),
            BEAT_SECS,
        )
        .step("jobs sandbox: the current step's Hand in waits on its count")
        .on_enter(|world: &mut World| {
            assert_eq!(verb(world, GOAL_HAND_IN), Some(false));
            info!(
                "jobs_sandbox: PASS the current goal step hands in from its detail, short for now"
            );
        })
        .until(frames(1))
        .add();
        row_icons(script)
    }

    /// The row icons through the pointer: the Rations and Escort Accept
    /// hovers, the Rations accept, the Escort's paid Drop and the Rations
    /// Drop hovers, then the Rations drop through its ask.
    fn row_icons(script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
        let accept = |row: usize| format!("{JOB_ACCEPT_PREFIX}{row}");
        // Rations pays 150 + 120 cr; the Escort 250 + 300 + 360 + 1,200 cr.
        let script = hover_reads(
            script,
            "the Rations Accept",
            accept(0),
            "Pays 270 cr",
            false,
        );
        let script = shoot_both(
            script,
            "jobs-icons-accept-phosphor.png",
            "jobs-icons-accept-hardware.png",
        );
        let script = hover_reads(
            script,
            "the Escort's disabled Accept",
            accept(1),
            "Pays 2,110 cr",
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
            "Costs 100 cr",
            false,
        );
        let drop = format!("{JOB_DROP_PREFIX}2");
        let script = hover_reads(
            script,
            "the Rations Drop",
            drop.clone(),
            "Costs 0 cr",
            false,
        )
        .click_named(
            "jobs sandbox: the Rations Drop asks",
            &drop,
            and(
                ui_node_present(JOB_ASK_CONFIRM),
                ui_node_present(JOB_ASK_BACK),
            ),
            BEAT_SECS,
        );
        let script = hover_reads(
            script,
            "the ask's Confirm",
            JOB_ASK_CONFIRM.to_string(),
            "Costs 0 cr",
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
