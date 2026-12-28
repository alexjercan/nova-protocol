//! The owner's save rule as a test: a world saved, exited and loaded plays
//! on exactly as the world that never exited.
//!
//! Branch A is the shipped headless app on a New Game open world over the
//! real base content: the player flies, station workers run, a hired escort
//! follows, a raider encounter engages, turrets fire, a job runs. After
//! `PLAY_BEFORE` fixed frames the player pauses and the leave save writes,
//! then A unpauses and plays `PLAY_AFTER` more. The save lands while the
//! HUD notice column shows a completed objective's line in its fade over two
//! pickup lines, a fourth line having pushed the oldest out, and the radar
//! holds a half-charged lock dwell. Branch B is a second shipped
//! app that boots to the menu and opens a copy of that save through the
//! production Load path (`open_world`, `resume_world`, New Game handoff),
//! then plays until its play clock reads what A's does. Both pause there and
//! are read the same way: every reflected component of every body with a
//! durable id and of everything under it, with each entity named by its id
//! path, plus the session resources and the RNG. The same read one tick
//! past the save must match too.
//!
//! Each time step is exactly one fixed tick (`STEP` = 1 / 64 s), so the two
//! branches step the same fixed ticks and a float that differs is state the
//! save did not carry, never a timing slip.

use std::{
    any::TypeId,
    collections::{BTreeMap, HashMap},
    fmt::Write as _,
    path::{Path, PathBuf},
    time::Duration,
};

use avian3d::{
    collision::contact_types::{ContactGraph, ContactId},
    dynamics::{joints::joint_graph::JointComponentId, solver::constraint_graph::ConstraintGraph},
    prelude::{
        AngularVelocity, ComputedCenterOfMass, FixedJoint, LinearVelocity, Position, RigidBody,
    },
};
use bevy::{
    ecs::{component::ComponentId, resource::IsResource, system::SystemIdMarker},
    prelude::*,
    time::TimeUpdateStrategy,
    window::PrimaryWindow,
};
use bevy_rand::prelude::{GlobalRng, WyRand};
use nova_achievements::prelude::AchievementStoreAccess;
use nova_assets::prelude::LoadedSectionPacks;
use nova_core::AppBuilder;
use nova_editor::EditorLogFeed;
use nova_events::prelude::{EntityId, GeneratedBodyId, Meters3, SectorCoord, WorldExtentType};
use nova_gameplay::prelude::{
    Chart, CivilizationRelations, ClockFreeze, EncounterFireCommand, Encounters, GameCargoTables,
    GameEncounters, GameItems, GameMode, GameRecipes, GameResearchTree, GameStates, GoalRecord,
    HireContract, ImpactSparkMarker, ItemDesignId, JobBoard, JobPostings, Jobs, OwnedStationMarker,
    PauseStates, PlayerFleetMarker, PlayerResearch, PlayerSpaceshipMarker, ResearchMoveType,
    ResearchNodeDesignId, RunCheats, ShipCredits, ShipInventory, SpaceshipRootMarker,
    StationAssignment, StationMarker, StationVisits,
};
use nova_hud::prelude::{
    hud_notice_lines, HudNotice, HudNoticeLineType, HudNoticeText, HudNoticeType,
};
use nova_interface::{
    deals::ShipSwitchCommand,
    jobs::JobAcceptCommand,
    nova_command::prelude::{
        command_shell_specs, resolve_command_line, CommandOutcome, CommandStatus,
    },
};
use nova_menu::prelude::NewGameScenario;
use nova_scenario::prelude::{
    GameScenarios, GameShipDesigns, GameStartRoles, OpenWorldSession, RockDesigns, StationBerth,
    StationBerthType,
};
use nova_ship::prelude::{
    live_structure_anchor, owned_station, CargoCanisterTaken, CargoIntakeSectionMarker,
    ChaseCameraInput, DockedShip, DockingConnection, DockingReleaseRequest, FleetJoinRequest,
    FlightPrediction, GameStyles, HullEnvelopeRadius, HullPose, MiningSectionHeld,
    NovaFlightSystems, PlaceholderArt, RadarSlot, RadarState, ShipHelmOrder, ShipMining,
    ShipMiningPhaseType, ShipOrderDirective, ShipOrderHelmAuthority, ShipOrderReports, SkinAssets,
    SpaceshipSectionSystems, StationPost, TakenStack, AI_FOLLOW_GAP, FLEET_SIDES,
};
use nova_sound::prelude::{LoopVoice, MusicVoice, SoundLoop, SoundLoudness, SoundVoice};
use nova_world::prelude::{
    CurrentSector, NovaWorldSystems, SectorJob, ThawedAfter, WorldClock, WorldConfig,
};
use nova_world_base::prelude::{
    create_world, open_world, resume_world, starting_station, HullRenameCommand,
    HullRenameTargetType, InterfaceRecord, LeaveSaveType, NovaLayeredWorld, ResearchCommand,
    ResumedInterface, SaveContent, SavedCraftPane, SavedFactionsPane, SavedHullPane,
    SavedInterfaceState, SavedInventoryActionType, SavedInventoryDraft, SavedInventoryPane,
    SavedInventoryPickType, SavedInventorySideType, SavedJobsPane, SavedJobsPickType,
    SavedPaneType, SavedProductionPane, SavedResearchPane, SavedShipJobFilterType,
    SavedShipKeyType, SavedShipsPane, SavedSlotStateType, SavedStationPickType, SavedStationsPane,
    SavedTableSort, StationLedgers, WorldSaveSession, WorldSaveStatus,
};

/// One update: one fixed tick of the default 64 Hz loop, exact in binary.
const STEP: Duration = Duration::from_micros(15_625);

/// The world seed and the role the New Game starts.
const SEED: u32 = 42;
const ROLE: &str = "base/bounty_hunter";

/// Fixed frames played after the save before the two branches are compared.
const PLAY_AFTER: u32 = 240;

/// The shipped headless app, stepped by hand.
fn shipped_app() -> App {
    let mut app = AppBuilder::headless().build();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(STEP));
    // The tests of this process share one config root variable, so a booted
    // app can read another test's achievements. An unlock posts a notice, and
    // a Load that unlocks again what its save had plays one sound more.
    app.insert_resource(AchievementStoreAccess::Inert);
    app.world_mut().spawn((
        Window {
            resolution: (1280, 720).into(),
            ..default()
        },
        PrimaryWindow,
    ));
    // A sector worker returns after a wall-clock time, and the frame that
    // collects it sets the play tick its cell goes live on. Waiting for each
    // worker in the frame that started it puts every cell on the same tick in
    // every run, so two runs of branch A play the same world.
    app.add_systems(
        Update,
        finish_sector_jobs
            .after(NovaWorldSystems::Request)
            .before(NovaWorldSystems::Collect),
    );
    if std::env::var_os("CONTINUITY_TRACE").is_some() {
        app.add_systems(FixedPreUpdate, trace_ship("pre"));
        app.add_systems(
            FixedUpdate,
            (
                trace_ship("flown")
                    .after(NovaFlightSystems)
                    .before(SpaceshipSectionSystems),
                trace_ship("burnt").after(SpaceshipSectionSystems),
            ),
        );
        app.add_systems(FixedLast, trace_ship("stepped"));
    }
    app.finish();
    app.cleanup();
    // Only the render plugins make this art, and a Load that rebuilds a loose
    // hull piece needs both. Whether a piece is loose at the save depends on
    // where the ships fly.
    app.init_resource::<PlaceholderArt>();
    app.init_resource::<SkinAssets>();
    app
}

/// Block until every sector worker in the air has returned.
fn finish_sector_jobs(jobs: Query<&SectorJob>) {
    while jobs.iter().any(|job| !job.is_finished()) {
        std::thread::sleep(Duration::from_micros(100));
    }
}

/// `CONTINUITY_TRACE=<id>`: every registered component of the bodies whose
/// id holds `<id>`, and of their children, at `at` of each fixed tick from
/// `CONTINUITY_TRACE_FROM` to `CONTINUITY_TRACE_TO` seconds of play (the
/// save lands on 20 s; by default a few ticks around it), on stderr.
fn trace_ship(at: &'static str) -> impl FnMut(&mut World) {
    move |world: &mut World| {
        let filter = std::env::var("CONTINUITY_TRACE").unwrap();
        let clock = world.resource::<WorldClock>().play_seconds;
        let bound = |name: &str, default: f64| {
            std::env::var(name).map_or(default, |value| value.parse().unwrap())
        };
        let window = bound("CONTINUITY_TRACE_FROM", 19.98)..=bound("CONTINUITY_TRACE_TO", 20.04);
        if !window.contains(&clock) {
            return;
        }
        let ships: Vec<Entity> = world
            .query_filtered::<(Entity, &EntityId), With<RigidBody>>()
            .iter(world)
            .filter(|(_, id)| id.0.contains(&filter))
            .map(|(ship, _)| ship)
            .collect();
        let registry = world.resource::<AppTypeRegistry>().clone();
        let registry = registry.read();
        for ship in ships {
            let mut bodies = vec![ship];
            if let Some(children) = world.get::<Children>(ship) {
                bodies.extend(children.iter());
            }
            for (index, body) in bodies.into_iter().enumerate() {
                for (path, text) in components(world, &registry, body, &mut Vec::new()) {
                    if path.contains("Aabb") || path.contains("Children") {
                        continue;
                    }
                    eprintln!("trace {clock:.6} {at} {ship}/{index}: {path} {text}");
                }
            }
        }
    }
}

fn game_state(app: &App) -> GameStates {
    app.world().resource::<State<GameStates>>().get().clone()
}

/// Step until `done`, sleeping a little so the asset and save tasks run.
fn update_until(app: &mut App, what: &str, done: impl Fn(&mut App) -> bool) {
    for _ in 0..20_000 {
        if done(app) {
            return;
        }
        app.update();
        std::thread::sleep(Duration::from_micros(200));
    }
    panic!("{what} never happened");
}

/// Boot the shipped app to the main menu.
fn boot() -> App {
    let mut app = shipped_app();
    update_until(&mut app, "the main menu", |app| {
        game_state(app) == GameStates::MainMenu
    });
    hold_sounds(&mut app);
    app
}

/// Every base sound, held so that none unloads while the test plays.
#[derive(Resource)]
struct HeldSounds(Vec<Handle<AudioSource>>);

/// Load and measure every base sound, and hold it.
///
/// A one-shot waits for its clip's loudness, and one too far away to hear goes
/// the frame it has it. A clip loads in wall-clock time, so without this a
/// busy PC leaves such a sound in one branch and not in the other.
fn hold_sounds(app: &mut App) {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/base/sounds");
    let assets = app.world().resource::<AssetServer>().clone();
    let held: Vec<Handle<AudioSource>> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".wav"))
        .map(|name| assets.load(format!("base/sounds/{name}")))
        .collect();
    assert!(!held.is_empty(), "the base game has sounds");
    app.insert_resource(HeldSounds(held));
    update_until(app, "the loudness of every base sound", |app| {
        let loudness = app.world().resource::<SoundLoudness>();
        let held = &app.world().resource::<HeldSounds>().0;
        held.iter().all(|sound| loudness.get(sound).is_some())
    });
}

fn play_seconds(app: &App) -> f64 {
    app.world().resource::<WorldClock>().play_seconds
}

fn player(app: &mut App) -> Option<Entity> {
    app.world_mut()
        .query_filtered::<Entity, With<PlayerSpaceshipMarker>>()
        .iter(app.world())
        .next()
}

fn armed(app: &App) -> bool {
    app.world()
        .contains_resource::<WorldConfig<NovaLayeredWorld>>()
}

fn session_saved(app: &App) -> Option<u64> {
    let session = app.world().get_resource::<WorldSaveSession>()?;
    match session.status() {
        WorldSaveStatus::Saved { generation } if session.is_idle() => Some(*generation),
        _ => None,
    }
}

/// New Game exactly as Create does it (`nova_menu::world_setup::on_create_world`).
fn new_game(app: &mut App, worlds: &Path) {
    new_game_as(app, worlds, SEED, ROLE);
}

fn new_game_as(app: &mut App, worlds: &Path, seed: u32, role: &str) {
    let world = app.world();
    let generator = NovaLayeredWorld::from_loaded(
        world.resource::<LoadedSectionPacks>(),
        world.resource::<GameStyles>(),
        world.resource::<GameItems>(),
        world.resource::<GameRecipes>(),
        world.resource::<GameResearchTree>(),
        world.resource::<GameCargoTables>(),
        world.resource::<RockDesigns>(),
        WorldExtentType::Unbounded,
    )
    .expect("the base content builds the generator");
    let start = starting_station(seed, &generator).expect("the seed has a start");
    let (folder, lock) = create_world(worlds, "Continuity").unwrap();
    app.insert_resource(WorldSaveSession::created(
        folder,
        lock,
        "Continuity".to_string(),
        seed,
        role.into(),
    ));
    app.insert_resource(OpenWorldSession {
        seed,
        role: role.into(),
        start,
    });
    hand_off_to_play(app);
}

/// The menu's handoff to the scenario load, shared by Create and Load.
fn hand_off_to_play(app: &mut App) {
    app.world_mut().resource_mut::<NewGameScenario>().0 = None;
    *app.world_mut().resource_mut::<GameMode>() = GameMode::NewGame;
    app.world_mut()
        .resource_mut::<NextState<GameStates>>()
        .set(GameStates::Playing);
}

/// Load the world `slug` under `worlds` exactly as the Load screen does
/// (`nova_menu::load_screen::poll_world_open`).
fn load_game(app: &mut App, worlds: &Path, slug: &str) {
    load_game_with(app, worlds, slug, |_| {});
}

fn load_game_with(
    app: &mut App,
    worlds: &Path,
    slug: &str,
    modify: impl FnOnce(&mut nova_world_base::prelude::WorldSaveState),
) {
    let world = app.world();
    let opened = open_world(worlds, slug, &SaveContent::of(world));
    let (folder, lock, header, mut state) = opened.unwrap_or_else(|refusal| {
        panic!("the saved world opens: {refusal}");
    });
    modify(&mut state);
    resume_world(app.world_mut(), folder, lock, &header, state);
    hand_off_to_play(app);
}

fn pause(app: &mut App, paused: bool) {
    app.world_mut()
        .resource_mut::<NextState<PauseStates>>()
        .set(if paused {
            PauseStates::Paused
        } else {
            PauseStates::Unpaused
        });
    app.update();
}

/// The start station's board has posted.
fn start_board_posted(app: &mut App) -> bool {
    let start_id = app.world().resource::<OpenWorldSession>().start.id.clone();
    app.world_mut()
        .query_filtered::<(&GeneratedBodyId, &JobBoard), With<StationMarker>>()
        .iter(app.world())
        .any(|(id, board)| *id == start_id && !board.0.is_empty())
}

/// The live play A sets up once the start docked the player: a held job, a
/// hired escort, the undock, a flight out, and a raider encounter.
fn start_live_play(app: &mut App) {
    let me = player(app).unwrap();
    // Disclosed fixture state: a purse deep enough for the hire.
    app.world_mut()
        .entity_mut(me)
        .insert(ShipCredits(1_000_000));
    let start_id = app.world().resource::<OpenWorldSession>().start.id.clone();
    let stations: Vec<(Entity, GeneratedBodyId, Option<JobBoard>)> = app
        .world_mut()
        .query_filtered::<(Entity, &GeneratedBodyId, Option<&JobBoard>), With<StationMarker>>()
        .iter(app.world())
        .map(|(e, id, board)| (e, id.clone(), board.cloned()))
        .collect();
    let (_, _, board) = stations
        .iter()
        .find(|(_, id, _)| *id == start_id)
        .expect("the start station is live");
    let board = board.clone().expect("the start station posts a board");
    for job in &board.0 {
        app.world_mut()
            .resource_mut::<Messages<JobAcceptCommand>>()
            .write(JobAcceptCommand { id: job.id.clone() });
    }
    let workers: Vec<Entity> = app
        .world_mut()
        .query::<(Entity, &StationAssignment)>()
        .iter(app.world())
        .filter(|(_, assignment)| assignment.station == start_id)
        .map(|(e, _)| e)
        .collect();
    eprintln!(
        "continuity: {} job(s) offered, {} worker(s)",
        board.0.len(),
        workers.len()
    );
    // The hire as the Ships pane's deal ends it: the join request with the
    // first shift. The pane's own price and side checks are its tests'.
    let start = stations
        .iter()
        .find(|(_, id, _)| *id == start_id)
        .map(|(e, ..)| *e)
        .unwrap();
    let now = app.world().resource::<WorldClock>().play_seconds;
    if let Some(&worker) = workers.first() {
        app.world_mut().trigger(FleetJoinRequest {
            entity: me,
            station: start,
            ship: worker,
            side: FLEET_SIDES[0],
            contract: HireContract::first_shift(100, 600.0, now),
        });
    }
    app.update();
    let held = app.world().resource::<Jobs>().held().len();
    let escorts = app
        .world_mut()
        .query_filtered::<(), With<PlayerFleetMarker>>()
        .iter(app.world())
        .count();
    eprintln!("continuity: {held} job(s) held, {escorts} escort(s)");
    app.world_mut()
        .trigger(DockingReleaseRequest { entity: me });
    for _ in 0..120 {
        app.update();
    }
    let at = app.world().get::<Position>(me).unwrap().0;
    let ahead = app.world().get::<Transform>(me).unwrap().forward();
    // As a scenario HELM order installs it: the order, its helm and an
    // empty report queue.
    app.world_mut().entity_mut(me).insert((
        ShipHelmOrder::new(
            "continuity_out".to_string(),
            ShipOrderDirective::Move {
                position: at + ahead * 3_000.0,
                arrival_standoff: None,
            },
        ),
        ShipOrderHelmAuthority,
        ShipOrderReports::default(),
    ));
}

/// Leave the interface as a player would before closing it, with every pane
/// off its default: the Jobs tab with the first held job picked; the Map's
/// Sectors layer at 1; the Hull pane's Catalogue on Weapons with its SOS tag;
/// the Inventory filtered on repair parts with a hull plate picked and
/// drafted and the Craft panel at 2 batches; Ships, Production and Factions
/// filtered and sorted, with the own ship and the first met civilization
/// picked. Put in through the Load's hand-over, the one door that takes the
/// whole record into the panes.
fn stage_interface(app: &mut App) {
    let me = player(app).expect("the player flies");
    let job = app
        .world()
        .resource::<Jobs>()
        .held()
        .first()
        .expect("the start board's job is held")
        .id
        .clone();
    let plate: ItemDesignId = "base/HullPlate".into();
    let met = app
        .world()
        .resource::<CivilizationRelations>()
        .met()
        .first()
        .copied();
    let sort = |column| {
        Some(SavedTableSort {
            column,
            descending: true,
        })
    };
    app.world_mut()
        .insert_resource(ResumedInterface(SavedInterfaceState {
            pane: SavedPaneType::Jobs,
            hull: SavedHullPane {
                catalogue_filter: nova_ship::prelude::GalleryCategory::Weapons,
                catalogue_sort: sort(1),
                rescue_refused: true,
            },
            inventory: SavedInventoryPane {
                filter: Some(nova_gameplay::prelude::ItemCategoryType::Repair),
                source: Some(SavedInventorySideType::Partner),
                selected: Some(SavedInventoryPickType::Item(
                    SavedInventorySideType::Own,
                    plate.clone(),
                )),
                draft: Some(SavedInventoryDraft {
                    action: SavedInventoryActionType::Jettison,
                    item: plate,
                    quantity: 1,
                }),
                own_descending: true,
                partner_descending: false,
            },
            craft: SavedCraftPane {
                batches: 2,
                descending: true,
            },
            jobs: SavedJobsPane {
                picked: Some(SavedJobsPickType::Job(job)),
                confirm_drop: None,
                confirm_refresh: None,
            },
            ships: SavedShipsPane {
                picked: Some(SavedShipKeyType::Ship(me)),
                job: SavedShipJobFilterType::Fleet,
                station: None,
                state: Some("Docked".to_string()),
                sort: sort(3),
            },
            stations: SavedStationsPane {
                picked: Some(SavedStationPickType::Docked),
                amount: 120,
            },
            production: SavedProductionPane {
                picked: None,
                station: None,
                state: Some(SavedSlotStateType::Blocked),
                sort: sort(4),
            },
            research: SavedResearchPane {
                picked: Some(ResearchNodeDesignId::from("base/twin_pdc")),
            },
            factions: SavedFactionsPane {
                picked: met,
                relation: Some(nova_gameplay::prelude::RelationType::Neutral),
                sort: sort(0),
            },
        }));
    app.update();
    assert_eq!(
        *app.world()
            .resource::<nova_interface::pane::InterfacePaneType>(),
        nova_interface::pane::InterfacePaneType::Jobs,
        "the panes took the staged record"
    );
    assert_eq!(
        app.world()
            .resource::<InterfaceRecord>()
            .state
            .hull
            .catalogue_filter,
        nova_ship::prelude::GalleryCategory::Weapons,
        "the record reads the staged panes back"
    );
}

/// Fire the first encounter of the catalog ahead of the player.
fn fire_encounter(app: &mut App) {
    let design = app
        .world()
        .resource::<GameEncounters>()
        .0
        .keys()
        .next()
        .cloned()
        .expect("the base content has an encounter");
    eprintln!("continuity: firing the encounter '{design}'");
    app.world_mut()
        .resource_mut::<Messages<EncounterFireCommand>>()
        .write(EncounterFireCommand { design });
}

/// Post `line` to the notice column.
fn post_notice(app: &mut App, line: HudNotice) {
    app.world_mut()
        .resource_mut::<Messages<HudNotice>>()
        .write(line);
}

/// Report a two-stack take on a player hull section that is no intake, so
/// the pickup tick reads it and no intake light or take sound plays: those
/// are the intake's own tests'.
fn report_take(app: &mut App) {
    let me = player(app).unwrap();
    let section = app
        .world_mut()
        .query_filtered::<(Entity, &ChildOf), (With<EntityId>, Without<CargoIntakeSectionMarker>)>()
        .iter(app.world())
        .find(|(_, parent)| parent.parent() == me)
        .map(|(section, _)| section)
        .expect("the player hull has a section");
    let items: Vec<_> = app
        .world()
        .resource::<GameItems>()
        .iter()
        .take(2)
        .map(|design| design.id.clone())
        .collect();
    let stacks = items
        .into_iter()
        .zip([(4, 16), (1, 6)])
        .map(|(item, (count, hold_total))| TakenStack {
            item,
            count,
            hold_total,
        })
        .collect();
    app.world_mut().trigger(CargoCanisterTaken {
        entity: section,
        stacks,
    });
}

/// Hold the radar half way through a lock dwell on the hired escort.
/// Disclosed fixture state: the headless app has no keyboard, and with the
/// hold never past its threshold the dwell holds its fill, as a held key
/// over the pause menu does.
fn charge_dwell(app: &mut App) {
    let me = player(app).unwrap();
    let escort = app
        .world_mut()
        .query_filtered::<Entity, With<PlayerFleetMarker>>()
        .iter(app.world())
        .next()
        .expect("the hired escort");
    app.world_mut().entity_mut(me).insert(RadarState {
        engaged: Some(RadarSlot::Combat),
        candidate: Some(escort),
        acquired: false,
        dwell_target: Some(escort),
        dwell_secs: 0.45,
        dwell_needed: 0.9,
    });
}

/// The HUD state the save must catch live: the notice contents, the drawn
/// alpha of the completed objective's line, and whether the radar dwell charges.
fn live_hud(app: &mut App) -> (Vec<HudNoticeLineType>, f32, bool) {
    let lines = hud_notice_lines(app.world())
        .into_iter()
        .map(|line| line.line)
        .collect();
    let world = app.world_mut();
    let alpha = world
        .query_filtered::<(&Text, &TextColor), With<HudNoticeText>>()
        .iter(world)
        .find(|(text, _)| text.0 == "CONTINUITY DONE")
        .map_or(0.0, |(_, color)| color.0.alpha());
    let dwelling = world
        .query_filtered::<&RadarState, With<PlayerSpaceshipMarker>>()
        .iter(world)
        .any(RadarState::is_dwelling);
    (lines, alpha, dwelling)
}

/// The name a component type reads by: its registered type path, or else the
/// name bevy keeps for it (with bevy's `debug` feature only) and its
/// `TypeId`, which both branches share since they run in one test binary.
fn type_label(registry: &bevy::reflect::TypeRegistry, world: &World, id: ComponentId) -> String {
    let info = world
        .components()
        .get_info(id)
        .expect("the component is registered");
    match info.type_id() {
        Some(type_id) => registry.get(type_id).map_or_else(
            || format!("{} {type_id:?}", info.name()),
            |registration| registration.type_info().type_path().to_string(),
        ),
        None => format!("dynamic {id:?}"),
    }
}

/// How a root with no durable id is named: the resource it holds, its
/// `Name`, or else the sorted names of its components.
fn root_label(registry: &bevy::reflect::TypeRegistry, world: &World, entity: Entity) -> String {
    if let Some(id) = world.get::<EntityId>(entity) {
        return id.0.clone();
    }
    if let Some(resource) = world.get::<IsResource>(entity) {
        return format!(
            "@resource {}",
            type_label(registry, world, resource.resource_component_id())
        );
    }
    if let Some(name) = world.get::<Name>(entity) {
        return format!("'{name}'");
    }
    let mut names: Vec<String> = world
        .inspect_entity(entity)
        .unwrap()
        .map(|(id, _)| type_label(registry, world, id))
        .collect();
    names.sort_unstable();
    format!("{{{}}}", names.join(", "))
}

/// The text two roots under one label are told apart by: every compared
/// component with each entity handle named as `known` names it, and the same
/// for each child in order. Two roots whose text is equal are
/// interchangeable, so their order does not matter. The text comes second
/// to the root's identity: its lines that name another entity or hold no
/// number.
fn root_fingerprint(
    world: &World,
    registry: &bevy::reflect::TypeRegistry,
    entity: Entity,
    known: &HashMap<String, String>,
) -> (String, String) {
    let mut identity = String::new();
    let mut text = String::new();
    let mut stack = vec![(entity, 0usize)];
    while let Some((entity, depth)) = stack.pop() {
        let _ = writeln!(identity, "@{depth}");
        let _ = writeln!(text, "@{depth}");
        // By type path: two apps list an entity's components in their own
        // component id order.
        let mut read = components(world, registry, entity, &mut Vec::new());
        read.sort_unstable();
        for (path, value) in read {
            if noise(path) || unread_by_the_sim(path) {
                continue;
            }
            let plain = projected(path, value.clone());
            let named = projected(path, relabel(&value, known));
            // What a root is, not where it is this frame: a component that
            // names another entity (the ship a marker marks), or one with no
            // number in it (a marker, a mode). Pose and colour ride the
            // frame, so a root sorted by them would swap with its neighbour
            // when a Load moves it a hair.
            if named != plain || !plain.bytes().any(|byte| byte.is_ascii_digit()) {
                let _ = writeln!(identity, "{path}={named}");
            }
            let _ = writeln!(text, "{path}={named}");
        }
        if let Some(children) = world.get::<Children>(entity) {
            stack.extend(children.iter().rev().map(|child| (child, depth + 1)));
        }
    }
    (identity, text)
}

/// Label `root` as `label` and every entity under it by its parent's label
/// and its own id or `Name`, with a count where two siblings share one.
fn label_tree(world: &World, root: Entity, label: String, labels: &mut HashMap<Entity, String>) {
    let mut stack = vec![(root, label)];
    while let Some((entity, label)) = stack.pop() {
        labels.insert(entity, label.clone());
        let Some(children) = world.get::<Children>(entity) else {
            continue;
        };
        let mut seen: HashMap<String, u32> = HashMap::new();
        for &child in children {
            let own = world
                .get::<EntityId>(child)
                .map(|id| id.0.clone())
                .or_else(|| world.get::<Name>(child).map(|n| n.to_string()))
                .unwrap_or_else(|| "_".to_string());
            let n = seen.entry(own.clone()).or_insert(0);
            *n += 1;
            stack.push((child, format!("{label}/{own}#{n}")));
        }
    }
}

/// Every name an entity can be read by in both branches: each root by its
/// durable id, its resource, its `Name` or its component set (see
/// [`root_label`]), and everything under it by [`label_tree`].
///
/// Roots that share a label (a HUD marker per target, a sound per voice) are
/// counted in the order of their [`root_fingerprint`], so the count follows
/// what they hold, not the spawn order a Load changes. The fingerprint names
/// the entities it points at by the labels the unique roots already have, so
/// a marker is told apart by the ship it marks.
///
/// Engine bookkeeping is not world state and is left out: observers and
/// registered systems are code the plugins add, the same in both apps. So
/// is the save notice: it reports the save session's own file writes, not
/// the world. The branch that plays on shows the save this test just made.
fn entity_labels(world: &mut World) -> HashMap<Entity, String> {
    let registry = world.resource::<AppTypeRegistry>().clone();
    let registry = registry.read();
    let mut groups: BTreeMap<String, Vec<Entity>> = BTreeMap::new();
    let all: Vec<Entity> = world
        .query_filtered::<Entity, (Without<ChildOf>, Without<Observer>, Without<SystemIdMarker>)>()
        .iter(world)
        .collect();
    for root in all {
        if world
            .get::<Name>(root)
            .is_some_and(|name| name.as_str() == "Save Notice")
        {
            continue;
        }
        // A spark is drawn and never read, and a save leaves it out: the
        // loaded world has none while the one that played on shows it out.
        if world.get::<ImpactSparkMarker>(root).is_some() {
            continue;
        }
        groups
            .entry(root_label(&registry, world, root))
            .or_default()
            .push(root);
    }
    let mut labels = HashMap::new();
    let mut shared = Vec::new();
    for (label, members) in groups {
        if let [only] = members[..] {
            label_tree(world, only, label, &mut labels);
        } else {
            shared.push((label, members));
        }
    }
    let known: HashMap<String, String> = labels
        .iter()
        .map(|(entity, label)| (entity.to_string(), label.clone()))
        .collect();
    for (label, members) in shared {
        let mut keyed: Vec<((String, String), Entity)> = members
            .into_iter()
            .map(|e| (root_fingerprint(world, &registry, e, &known), e))
            .collect();
        keyed.sort_by(|a, b| a.0.cmp(&b.0));
        for (n, (_, e)) in keyed.into_iter().enumerate() {
            label_tree(world, e, format!("{label}#{}", n + 1), &mut labels);
        }
    }
    labels
}

/// Replace every `{index}v{generation}` entity handle in `text` with the
/// label of that entity, or `E?` for one no label names. bevy's placeholder
/// handle reads `E?` too: a Load gives it to a reference whose body died
/// before the save, where the world that never exited kept the dead handle.
/// Neither names an entity.
fn relabel(text: &str, by_handle: &HashMap<String, String>) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < bytes.len() {
        let boundary = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
        if boundary && bytes[i].is_ascii_digit() {
            let mut j = i;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'v' {
                let mut k = j + 1;
                while k < bytes.len() && bytes[k].is_ascii_digit() {
                    k += 1;
                }
                let end = k == bytes.len() || !bytes[k].is_ascii_alphanumeric();
                if k > j + 1 && end {
                    let handle = &text[i..k];
                    out.push_str(by_handle.get(handle).map_or("E?", String::as_str));
                    i = k;
                    continue;
                }
            }
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out.replace("PLACEHOLDER", "E?")
}

/// Components and resources whose value is engine bookkeeping that two apps
/// number differently, not world state:
///
/// - the hierarchy links: the labels already name each entity by its place;
/// - avian's slot in its solver array, handed out in query order each step,
///   and its slots in the broadphase tree and the island graph;
/// - the resource entity's own component id;
/// - avian's constraint graph, a bit set per colour indexed by entity
///   index: the contacts it colours are compared on the contact graph;
/// - avian's last physics tick, a change tick of the app's own;
/// - avian's diagnostics: step timings read off the wall clock and the step
///   count since the app booted, read by no system;
/// - bevy's UI stack and each node's index in it: ties between nodes of
///   equal `ZIndex` break by entity index, and no sim system reads either;
/// - a text's glyph layout: render-only, each glyph's slot in the font
///   atlas, packed in the order the app first drew it. The text itself is
///   compared on `Text` and its spans.
fn noise(type_path: &str) -> bool {
    [
        "bevy_ecs::hierarchy::Children",
        "bevy_ecs::hierarchy::ChildOf",
        "avian3d::dynamics::solver::solver_body::SolverBodyIndex",
        "avian3d::collider_tree::proxy_key::ColliderTreeProxyKey",
        "avian3d::dynamics::solver::islands::BodyIslandNode",
        "bevy_ecs::resource::IsResource",
        "avian3d::dynamics::solver::constraint_graph::ConstraintGraph",
        "avian3d::schedule::LastPhysicsTick",
        "avian3d::collision::diagnostics::CollisionDiagnostics",
        "avian3d::collider_tree::diagnostics::ColliderTreeDiagnostics",
        "avian3d::dynamics::solver::diagnostics::SolverDiagnostics",
        "avian3d::spatial_query::diagnostics::SpatialQueryDiagnostics",
        "avian3d::diagnostics::total::PhysicsTotalDiagnostics",
        "avian3d::diagnostics::total::PhysicsStepStart",
        "bevy_ui::stack::UiStack",
        "bevy_ui::stack::ComputedStackIndex",
        "bevy_text::pipeline::TextLayoutInfo",
    ]
    .contains(&type_path)
}

/// A component's text as the compare reads it: a clock without its age
/// ([`clock_text`]), an asset handle with a path by that path alone (two
/// apps number assets in load order), and a voice's playback settings
/// without the volume and start position. bevy reads `PlaybackSettings`
/// once, when it builds the voice's sink; from then on the engine writes the
/// gain to the sink each frame and the sink holds the place in the clip, so
/// what is left in it is the gain and place on the frame the voice was
/// built. The music's place is compared on its `MusicVoice`.
fn projected(type_path: &str, text: String) -> String {
    let text = clock_text(type_path, text);
    let text = handles_by_path(&text);
    if type_path != "bevy_audio::audio::PlaybackSettings" {
        return text;
    }
    text.split(", ")
        .filter(|field| !field.contains("volume: ") && !field.starts_with("start_position: "))
        .collect::<Vec<_>>()
        .join(", ")
}

/// `text` as it is, or past 4096 bytes its head and the hash of the whole:
/// a collider's mesh or a content catalog compares whole without filling
/// the diff.
fn long_hashed(text: String) -> String {
    if text.len() <= 4096 {
        return text;
    }
    let mut hasher = std::hash::DefaultHasher::new();
    std::hash::Hash::hash(&text, &mut hasher);
    let head: String = text.chars().take(160).collect();
    format!(
        "{head}... {} bytes, hash {:016x}",
        text.len(),
        std::hash::Hasher::finish(&hasher)
    )
}

/// `text` with the slot of each asset handle that names a path dropped.
fn handles_by_path(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("index: AssetIndex { ") {
        let Some(close) = rest[at..].find(" }, ") else {
            break;
        };
        let end = at + close + " }, ".len();
        let tail = &rest[end..];
        let handle_end = tail.find(" }").unwrap_or(tail.len());
        out.push_str(&rest[..at]);
        if !tail[..handle_end].contains("path: Some(") {
            out.push_str(&rest[at..end]);
        }
        rest = tail;
    }
    out.push_str(rest);
    out
}

/// A bevy clock's text without its age: the time since the app booted, and
/// for the real clock the instants it booted and last ran at. Two apps boot
/// at different times; the play clock a save carries is the `WorldClock`,
/// compared whole. A system that reads an app clock's age writes what it
/// read into compared state, so a Load that changed it still shows.
fn clock_text(type_path: &str, text: String) -> String {
    if !type_path.starts_with("bevy_time::time::Time<") {
        return text;
    }
    text.split(", ")
        .filter(|field| {
            !(field.starts_with("elapsed")
                || field.contains("startup: ")
                || field.starts_with("first_update: ")
                || field.starts_with("last_update: ")
                || field.starts_with("tv_nsec: "))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Components that no sim system reads back, so a value a Load does not
/// carry cannot change how the world plays on:
///
/// - `PreSolveDelta*`: the XPBD solver's scratch. avian writes it in each
///   substep for a joint-bound body, before its one reader in that same
///   substep. A body that left its joint keeps the last value, unread.
fn unread_by_the_sim(type_path: &str) -> bool {
    [
        "avian3d::physics_transform::transform::PreSolveDeltaPosition",
        "avian3d::physics_transform::transform::PreSolveDeltaRotation",
    ]
    .contains(&type_path)
}

/// Components avian requires with a `Collider` and leaves behind when it
/// is removed: a shed fixture drops its collider as it comes off the ship.
/// On an entity with no `Collider` no avian system reads them, and the
/// values left are the ones from the last step the collider stood.
fn collider_leftover(type_path: &str) -> bool {
    [
        "avian3d::collision::collider::ColliderAabb",
        "avian3d::collision::collider::collider_transform::ColliderTransform",
        "avian3d::dynamics::rigid_body::mass_properties::components::collider::ColliderMassProperties",
    ]
    .contains(&type_path)
}

/// Values that hold a set as a list in entity order, which a Load numbers
/// differently: every reader treats them as sets (a section's neighbours, the
/// meshes a camera draws, the juice throttle's stamps by body), so the digest
/// sorts them once each entity reads as its label.
fn set_like(type_path: &str) -> bool {
    [
        "nova_gameplay::integrity::components::ConnectedTo",
        "bevy_camera::visibility::VisibleEntities",
        "nova_gameplay::juice::JuiceThrottle",
    ]
    .contains(&type_path)
}

/// `Name([a, b, c])` with its list sorted. The list splits only at its own
/// commas, not at those inside an item's brackets or quotes.
fn sorted_list(text: &str) -> String {
    let (Some(open), Some(close)) = (text.find('['), text.rfind(']')) else {
        return text.to_string();
    };
    let list = &text[open + 1..close];
    let mut items: Vec<&str> = Vec::new();
    let (mut depth, mut quoted, mut start) = (0_i32, false, 0);
    let mut chars = list.char_indices();
    while let Some((at, c)) = chars.next() {
        match c {
            '\\' if quoted => {
                chars.next();
            }
            '"' => quoted = !quoted,
            '(' | '[' | '{' if !quoted => depth += 1,
            ')' | ']' | '}' if !quoted => depth -= 1,
            ',' if !quoted && depth == 0 => {
                items.push(list[start..at].trim_start());
                start = at + 1;
            }
            _ => {}
        }
    }
    items.push(list[start..].trim_start());
    items.sort_unstable();
    format!("{}{}{}", &text[..=open], items.join(", "), &text[close..])
}

/// Components the reflected read skips, by type:
///
/// - [`FlightPrediction`]: the path the HUD and the Map show. Its age
///   reference is a time on the app's own fixed clock, so [`components`]
///   writes it with its [`FlightPrediction::seed_age`] instead.
///
/// - [`SoundLoop`] and [`LoopVoice`]: an engine hum and its voice link. They
///   carry no reflection, so [`components`] writes their text itself: the
///   hum's clip by path, its category, intensity and rate, and the voice it
///   links.
/// - [`MusicVoice`]: a music track the deck plays, with its fade and its
///   place in the song. [`components`] writes its `Debug` text, the clip by
///   path.
/// - [`SoundVoice`]: a sound the engine plays. [`components`] writes its
///   clip by path, its category, place, group, loop flag, intensity and
///   rate.
/// - [`ThawedAfter`]: the play seconds a body stood frozen, stamped by the
///   thaw. Every reader takes it under `Added<..>` on the thaw frame, so a
///   stamp that stays has no reader after that frame.
/// - `PreviousGlobalTransform`: the render prepass's copy of last frame's
///   pose for motion vectors. bevy adds it to a mesh the frame a prepass
///   camera first draws it; no sim system reads it.
/// - `PreviousState<PauseStates>`: the pause state the app left last. Branch
///   A paused for its save and B never did; no system reads it.
/// - [`EditorLogFeed`]: the editor's tail of WARN and ERROR log lines. The
///   log layer that fills it installs once per process, so only the first
///   app this test boots has it.
fn unread(type_id: TypeId) -> bool {
    [
        TypeId::of::<FlightPrediction>(),
        TypeId::of::<SoundLoop>(),
        TypeId::of::<LoopVoice>(),
        TypeId::of::<MusicVoice>(),
        TypeId::of::<SoundVoice>(),
        TypeId::of::<ThawedAfter>(),
        TypeId::of::<bevy::pbr::PreviousGlobalTransform>(),
        TypeId::of::<bevy::state::state::PreviousState<PauseStates>>(),
        TypeId::of::<EditorLogFeed>(),
    ]
    .contains(&type_id)
}

/// Every registered component of `entity` as `(type path, Debug text)`,
/// naming the components no type is registered for into `blind`.
///
/// Read through `ReflectFromPtr`, which every reflected type registers, so
/// a component without `#[reflect(Component)]` is compared too.
fn components<'w>(
    world: &'w World,
    registry: &'w bevy::reflect::TypeRegistry,
    entity: Entity,
    blind: &mut Vec<String>,
) -> Vec<(&'w str, String)> {
    let entity_ref = world.entity(entity);
    let mut out = Vec::new();
    for (id, info) in world.inspect_entity(entity).unwrap() {
        if info.type_id().is_some_and(unread) {
            continue;
        }
        let Some(registration) = info.type_id().and_then(|type_id| registry.get(type_id)) else {
            blind.push(format!("{} {:?}", info.name(), info.type_id()));
            continue;
        };
        let Some(from_ptr) = registration.data::<bevy::reflect::ReflectFromPtr>() else {
            blind.push(format!("{} {:?}", info.name(), info.type_id()));
            continue;
        };
        if Some(from_ptr.type_id()) != info.type_id() {
            blind.push(format!("{} {:?}", info.name(), info.type_id()));
            continue;
        }
        let Ok(ptr) = entity_ref.get_by_id(id) else {
            continue;
        };
        // SAFETY: `ptr` holds this component, of the type `from_ptr` casts.
        let value = unsafe { from_ptr.ptr_as_reflect(ptr) };
        out.push((registration.type_info().type_path(), format!("{value:?}")));
    }
    // An asset built in code has no path, and its slot is the order the app
    // built it in: such a mesh or material is compared by its contents.
    for (path, value) in &mut out {
        if !value.contains("path: None") {
            continue;
        }
        let contents = match *path {
            "bevy_mesh::components::Mesh3d" => entity_ref
                .get::<Mesh3d>()
                .map(|mesh| format!("{:?}", world.resource::<Assets<Mesh>>().get(&mesh.0))),
            "bevy_pbr::mesh_material::MeshMaterial3d<bevy_pbr::pbr_material::StandardMaterial>" => {
                entity_ref
                    .get::<MeshMaterial3d<StandardMaterial>>()
                    .map(|material| {
                        format!(
                            "{:?}",
                            world
                                .resource::<Assets<StandardMaterial>>()
                                .get(&material.0)
                        )
                    })
            }
            _ => None,
        };
        if let Some(contents) = contents {
            let mut hasher = std::hash::DefaultHasher::new();
            std::hash::Hash::hash(&contents, &mut hasher);
            *value = format!(
                "built in code, contents {:016x}",
                std::hash::Hasher::finish(&hasher)
            );
        }
    }
    // A joint's `JointComponentId` is the id this app gave the joint's
    // component type, numbered in the order the app registered its types.
    // The first app this binary boots registers one type more ahead of
    // avian's joints (the editor's log feed, see [`unread`]), so one joint
    // type reads one id apart in a later app. It is read by the type it
    // names. The joint itself, its bodies, frames and compliance, compares
    // whole on its own component.
    if let Some(joint) = entity_ref.get::<JointComponentId>() {
        let named = joint.id().map(|id| type_label(registry, world, id));
        for (path, value) in &mut out {
            if *path == "avian3d::dynamics::joints::joint_graph::plugin::JointComponentId" {
                *value = format!("JointComponentId({named:?})");
            }
        }
    }
    if let Some(path) = entity_ref.get::<FlightPrediction>() {
        let age = path.seed_age(world.resource::<Time<Fixed>>().elapsed());
        out.push((
            "nova_ship::flight::prediction::FlightPrediction",
            format!(
                "FlightPrediction {{ action: {:?}, points: {:?}, flip_index: {:?}, seed_age: \
                 {age:?}, sample_interval: {:?}, final_point_time: {:?}, end: {:?}, \
                 flown_point: {:?} }}",
                path.action,
                path.points,
                path.flip_index,
                path.sample_interval,
                path.final_point_time,
                path.end,
                path.flown_point
            ),
        ));
    }
    if let Some(hum) = entity_ref.get::<SoundLoop>() {
        out.push((
            "nova_sound::play::SoundLoop",
            format!(
                "SoundLoop {{ sound: {:?}, category: {:?}, intensity: {:?}, rate: {:?} }}",
                hum.sound.path(),
                hum.category,
                hum.intensity,
                hum.rate
            ),
        ));
    }
    if let Some(voice) = entity_ref.get::<LoopVoice>() {
        out.push(("nova_sound::play::LoopVoice", format!("{voice:?}")));
    }
    if let Some(voice) = entity_ref.get::<MusicVoice>() {
        out.push(("nova_sound::music::MusicVoice", format!("{voice:?}")));
    }
    by_value(&entity_ref, &mut out);
    if let Some(queue) = entity_ref
        .get::<nova_events::engine::GameEventQueue<nova_scenario::prelude::NovaEventWorld>>()
    {
        out.push((
            "nova_events::engine::GameEventQueue",
            format!("{:?}", queue.events),
        ));
    }
    if let Some(throttle) = entity_ref.get::<nova_gameplay::prelude::JuiceThrottle>() {
        let stamps: Vec<String> = throttle
            .stamps()
            .map(|(key, at)| format!("{key:?} at {at:?}"))
            .collect();
        out.push(("nova_gameplay::juice::JuiceThrottle", format!("{stamps:?}")));
    }
    if let Some(repeat) = entity_ref.get::<nova_sound::prelude::SoundRepeat>() {
        let now = world.resource::<Time<Virtual>>().elapsed();
        let mut ages: Vec<String> = repeat
            .world_ages(now)
            .into_iter()
            .map(|(sound, group, age)| {
                let path = sound.path();
                format!("{path:?} {group:?} age {age:?}")
            })
            .collect();
        ages.sort_unstable();
        out.push(("nova_sound::play::SoundRepeat world", format!("{ages:?}")));
    }
    if let Some(voice) = entity_ref.get::<SoundVoice>() {
        out.push((
            "nova_sound::play::SoundVoice",
            format!(
                // The type name is an argument: the engine's source scan
                // reads a literal voice here as one built outside it.
                "{} {{ sound: {:?}, category: {:?}, place: {:?}, group: {:?}, \
                 looping: {}, intensity: {:?}, rate: {:?} }}",
                "SoundVoice",
                voice.sound.path(),
                voice.category,
                voice.place,
                voice.group,
                voice.looping,
                voice.intensity,
                voice.rate
            ),
        ));
    }
    out
}

/// Components and resources that carry no reflection, read by their
/// `Debug` text: every one that holds sim or presentation state, the
/// content the world plays by and the app state around it. What stays
/// unread is listed in `@unregistered components` by name only, and is an
/// engine cache no system reads as state (see the module docs of each).
fn by_value<'w>(entity_ref: &EntityRef<'w>, out: &mut Vec<(&'w str, String)>) {
    macro_rules! read {
        ($($t:ty),* $(,)?) => {
            $(
                if let Some(value) = entity_ref.get::<$t>() {
                    out.push((std::any::type_name::<$t>(), format!("{value:?}")));
                }
            )*
        };
    }
    read!(
        // Bodies and their parts.
        avian3d::prelude::Collider,
        nova_ship::prelude::SectionBuildConfig,
        nova_ship::prelude::ShipDesignSections,
        nova_ship::prelude::SensorContacts,
        nova_ship::prelude::AmmoReserveWarnings,
        nova_ship::prelude::BurnPush,
        nova_events::prelude::GeneratedBodyId,
        nova_world::prelude::SectorRoot,
        nova_world::prelude::SectorClusterTypes,
        nova_world::prelude::SectorPlanetoids,
        nova_scenario::prelude::ScenarioHandlerId,
        nova_scenario::prelude::PlanetRenderBody,
        nova_scenario::prelude::AsteroidField,
        nova_gameplay::prelude::WorkerRunProgress,
        StationAssignment,
        HireContract,
        JobBoard,
        nova_gameplay::prelude::MapContactCode,
        nova_interface::hull::SectionCode,
        // Voices.
        // The HUD and the interface tree.
        nova_ui::widget::prelude::ThemedRadius,
        nova_ui::widget::prelude::ThemedText,
        nova_ui::widget::prelude::ThemedBorder,
        nova_ui::hud::ThemedChip,
        nova_ui::hud::ChipText,
        nova_ui::widget::prelude::ButtonCueType,
        nova_ui::widget::prelude::ButtonCueMute,
        nova_ship::prelude::SkyboxConfig,
        // The world and its stream.
        WorldConfig<NovaLayeredWorld>,
        nova_world::prelude::CurrentSector,
        nova_world::prelude::FrozenSectors,
        nova_world::prelude::ReadySectors,
        nova_world_base::prelude::StationLedgers,
        nova_gameplay::prelude::PlayerResearch,
        nova_world_base::prelude::InterfaceRecord,
        nova_gameplay::prelude::CargoCanisterIdAllocator,
        nova_gameplay::prelude::CarveShardTally,
        nova_gameplay::prelude::GoalProgress,
        nova_gameplay::prelude::PresentationClock,
        nova_gameplay::prelude::ChartSectorEdge,
        // The tabs the run shows: a Load gives the same set.
        nova_gameplay::prelude::InterfaceFeatures,
        nova_gameplay::prelude::UnsavedWork,
        nova_scenario::prelude::SpentHandlers,
        OpenWorldSession,
        nova_scenario::prelude::GeneratedMarks,
        nova_scenario::prelude::CurrentScenario,
        nova_scenario::prelude::NewGameStart,
        nova_scenario::prelude::ScenarioLoadGate,
        nova_scenario::prelude::ScenarioStartFailure,
        nova_ship::prelude::CargoPickupReadiness,
        nova_ship::prelude::DockForecasts,
        // Sound and music.
        nova_sound::prelude::SoundFreeze,
        nova_sound::prelude::HarnessMute,
        nova_sound::prelude::VoiceMix,
        nova_sound::prelude::MusicDeck,
        nova_scenario::prelude::ScenarioMusic,
        nova_scenario::prelude::MusicHits,
        nova_scenario::prelude::MusicDirector,
        // The camera.
        nova_ship::prelude::ChaseZoom,
        nova_ship::prelude::SpaceshipCameraControlMode,
        // The HUD.
        nova_hud::prelude::HudReadouts,
        nova_hud::prelude::ObjectiveNotifications,
        nova_hud::prelude::HudShellEnvelopes,
        nova_hud::prelude::StoryFeed,
        nova_hud::prelude::CinematicTitle,
        nova_hud::prelude::CinematicPrompt,
        nova_hud::prelude::TargetInsetRenderTarget,
        // The interface panes.
        nova_interface::terminal::NovaOsFlightLog,
        nova_interface::stations::StationsRuntime,
        nova_interface::ships::ShipsRuntime,
        nova_interface::hull::HullViewSubject,
        nova_interface::production::ProductionRuntime,
        nova_interface::research::ResearchRuntime,
        nova_interface::pane::InterfacePaneType,
        nova_interface::pane::BalanceCountUp,
        nova_interface::jobs::JobsRuntime,
        nova_interface::inventory::InventoryRuntime,
        nova_interface::factions::FactionsRuntime,
        nova_interface::deals::DealsRuntime,
        nova_interface::craft::CraftRuntime,
        // Input.
        nova_input::prelude::ActiveContexts,
        nova_ui::input_mode::InputMode,
        State<PauseStates>,
        State<GameStates>,
        // Content: loaded the same in both apps.
        GameStyles,
        GameScenarios,
        GameShipDesigns,
        GameStartRoles,
        nova_scenario::prelude::GameStationDesigns,
        nova_scenario::prelude::GameMusicTracks,
        nova_scenario::prelude::GameCampaigns,
        nova_ship::prelude::GameSections,
        GameItems,
        GameRecipes,
        GameEncounters,
        GameResearchTree,
        GameCargoTables,
        nova_gameplay::prelude::GameObjectives,
        LoadedSectionPacks,
        // Settings and the app shell around the world.
        nova_input::prelude::InputBindings,
        nova_ui::theme::registry::SelectedUiTheme,
        nova_ui::theme::registry::GameUiThemes,
        nova_training::prelude::TrainingProgress,
        nova_assets::prelude::EnabledMods,
        nova_assets::prelude::ModQuarantine,
    );
}

/// The world as both branches are compared: `key -> value`.
fn digest(world: &mut World) -> BTreeMap<String, String> {
    let labels = entity_labels(world);
    let by_handle: HashMap<String, String> = labels
        .iter()
        .map(|(entity, label)| (entity.to_string(), label.clone()))
        .collect();
    let registry = world.resource::<AppTypeRegistry>().clone();
    let registry = registry.read();
    let mut out = BTreeMap::new();
    for (&entity, label) in &labels {
        let mut blind = Vec::new();
        let collider = world.get::<avian3d::prelude::Collider>(entity).is_some();
        for (path, value) in components(world, &registry, entity, &mut blind) {
            if noise(path) || unread_by_the_sim(path) || (!collider && collider_leftover(path)) {
                continue;
            }
            let key = format!("{label} :: {path}");
            if out.contains_key(&key) {
                panic!("two entities read as '{label}'");
            }
            let text = projected(path, relabel(&value, &by_handle));
            let text = if set_like(path) {
                sorted_list(&text)
            } else {
                text
            };
            out.insert(key, long_hashed(text));
        }
        if !blind.is_empty() {
            blind.sort_unstable();
            out.insert(
                format!("{label} :: @unregistered components"),
                blind.join(", "),
            );
        }
    }
    let mut resource = |name: &str, value: String| {
        out.insert(format!("@{name}"), relabel(&value, &by_handle));
    };
    resource(
        "WorldClock",
        format!("{:?}", world.resource::<WorldClock>()),
    );
    resource("Jobs", format!("{:?}", world.resource::<Jobs>()));
    resource(
        "JobPostings",
        format!("{:?}", world.resource::<JobPostings>()),
    );
    resource(
        "StationVisits",
        format!("{:?}", world.resource::<StationVisits>()),
    );
    resource(
        "CivilizationRelations",
        format!("{:?}", world.resource::<CivilizationRelations>()),
    );
    resource(
        "Encounters",
        format!("{:?}", world.resource::<Encounters>()),
    );
    resource(
        "GoalRecord",
        format!("{:?}", world.resource::<GoalRecord>()),
    );
    resource("Chart", format!("{:?}", world.resource::<Chart>()));
    resource("RunCheats", format!("{:?}", world.resource::<RunCheats>()));
    let rng: Vec<String> = world
        .query_filtered::<&WyRand, With<GlobalRng>>()
        .iter(world)
        .map(|rng| format!("{rng:?}"))
        .collect();
    resource("GlobalRng", format!("{rng:?}"));
    contacts(world, &mut resource);
    out
}

/// avian's contact pairs and the solver's colours, which no component
/// holds: each pair by its contact id, with its collider order, flags,
/// manifolds and warm-start impulses; the free ids the next pair takes;
/// the order of the active and sleeping lists; and each colour's
/// manifolds in solve order.
fn contacts(world: &World, resource: &mut impl FnMut(&str, String)) {
    let graph = world.resource::<ContactGraph>();
    let slots = graph.edges.raw_edges().len();
    let mut holes = Vec::new();
    for id in 0..slots {
        let contact = ContactId(u32::try_from(id).unwrap());
        match graph.get_by_id(contact) {
            // `manifold_count_change` is left out: avian writes it in each
            // narrow-phase pass before its one read in that pass.
            Some((edge, pair)) => resource(
                &format!("ContactGraph #{id}"),
                format!(
                    "{edge:?} contact {:?} colliders {:?} bodies {:?} manifolds {:?} \
                     speculative {:?} recycling {:?} flags {:?}",
                    pair.contact_id,
                    (pair.collider1, pair.collider2),
                    (pair.body1, pair.body2),
                    pair.manifolds,
                    pair.speculative_distance,
                    pair.recycling_cache,
                    pair.flags
                ),
            ),
            None => holes.push(id),
        }
    }
    resource("ContactGraph slots", format!("{slots}, free {holes:?}"));
    let order = |pairs: &[avian3d::collision::contact_types::ContactPair]| -> String {
        let ids: Vec<u32> = pairs.iter().map(|pair| pair.contact_id.0).collect();
        format!("{ids:?}")
    };
    resource("ContactGraph active", order(graph.active_pairs()));
    resource("ContactGraph sleeping", order(graph.sleeping_pairs()));
    for (index, colour) in world
        .resource::<ConstraintGraph>()
        .colors
        .iter()
        .enumerate()
    {
        if !colour.manifold_handles.is_empty() {
            resource(
                &format!("ConstraintGraph colour {index}"),
                format!("{:?}", colour.manifold_handles),
            );
        }
    }
}

/// The lines where `a` and `b` differ, and how many keys differ. A key that
/// only one branch holds (an entity or a component the other lacks) is a
/// difference, so the two key sets must match too.
fn diff(a: &BTreeMap<String, String>, b: &BTreeMap<String, String>) -> (usize, String) {
    let mut text = String::new();
    let mut count = 0;
    let mut keys: Vec<&String> = a.keys().chain(b.keys()).collect();
    keys.sort();
    keys.dedup();
    for key in keys {
        match (a.get(key), b.get(key)) {
            (Some(x), Some(y)) if x == y => {}
            (x, y) => {
                count += 1;
                let _ = writeln!(text, "{key}\n  A: {x:?}\n  B: {y:?}");
            }
        }
    }
    (count, text)
}

/// Play `frames` fixed frames.
fn play(app: &mut App, frames: u32) {
    for _ in 0..frames {
        app.update();
    }
}

/// What the live play has running, for the log.
fn census(app: &mut App) -> String {
    let world = app.world_mut();
    let ships = world
        .query_filtered::<(), With<SpaceshipRootMarker>>()
        .iter(world)
        .count();
    let escorts = world
        .query_filtered::<(), With<PlayerFleetMarker>>()
        .iter(world)
        .count();
    let docked = world
        .query_filtered::<(), With<DockedShip>>()
        .iter(world)
        .count();
    let jobs = world.resource::<Jobs>().held().len();
    let live = world.resource::<Encounters>().live.is_some();
    format!(
        "{ships} ship(s), {escorts} escort(s), {docked} docked, {jobs} job(s), encounter live \
         {live}, clock {:.4}",
        world.resource::<WorldClock>().play_seconds
    )
}

/// Copy the world folder `from` into `to`, so the Load opens its own copy:
/// A keeps the original's lock.
fn copy_world(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        if name == "world.lock" {
            continue;
        }
        std::fs::copy(entry.path(), to.join(&name)).unwrap();
    }
}

fn report_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("save_continuity")
}

/// Play until the play clock reads `seconds`.
fn play_to(app: &mut App, seconds: f64) {
    update_until(app, "the play clock", |app| play_seconds(app) >= seconds);
}

/// Where branch A stood at its save and at the compare.
struct BranchA {
    saved_at: f64,
    target: f64,
    /// The world one fixed tick past the save.
    first: BTreeMap<String, String>,
    /// The world `PLAY_AFTER` fixed ticks past the save.
    digest: BTreeMap<String, String>,
    /// The player's research one fixed tick past the save, when the branch
    /// owns the start station.
    research: Option<PlayerResearch>,
}

/// The player's research: done, queue, kept units, banked seconds and
/// settle clock.
fn research_books(app: &App) -> PlayerResearch {
    app.world().resource::<PlayerResearch>().clone()
}

/// Write `command` and run one frame.
fn research_command(app: &mut App, command: ResearchCommand) {
    app.world_mut()
        .resource_mut::<Messages<ResearchCommand>>()
        .write(command);
    app.update();
}

/// Queue three nodes the player is ready for while the player controls the
/// owned start station `start`, run [`RESEARCH_RUN_UNITS`] units of the
/// first from its hold, move the third First and Cancel the old head: the
/// queue the Load must give back, with the whole unit the old head keeps
/// and the new head's banked seconds. Disclosed fixture state: the Research
/// packs in the controlled station's hold.
///
/// Half a node is ten units or more, minutes of play; a unit and a quarter
/// keep a whole unit across the Cancel and bank part of the next; the first
/// save lands at about 31 s ([`STATION_SAVES`]).
fn queue_research(app: &mut App, start: Entity) {
    let pack = ItemDesignId::from("base/ResearchPack");
    let held = research_books(app).held();
    let tree = app.world().resource::<GameResearchTree>();
    let ready: Vec<(ResearchNodeDesignId, f32)> = tree
        .iter()
        .filter(|node| {
            !held.contains(&node.id)
                && node.needs.iter().all(|need| held.contains(need))
                && node.costs.len() == 1
                && node.costs[0].item == pack
        })
        .map(|node| (node.id.clone(), node.costs[0].duration_secs))
        .take(3)
        .collect();
    assert_eq!(ready.len(), 3, "the player is ready for three nodes");
    app.world_mut()
        .resource_scope(|world, items: Mut<GameItems>| {
            world
                .get_mut::<ShipInventory>(start)
                .unwrap()
                .add(&items, &pack, 50);
        });
    for (node, _) in &ready {
        research_command(app, ResearchCommand::Research { node: node.clone() });
    }
    let nodes: Vec<ResearchNodeDesignId> = ready.iter().map(|(node, _)| node.clone()).collect();
    assert_eq!(
        research_books(app).queue,
        nodes,
        "Research queues in press order"
    );
    let unit = f64::from(ready[0].1);
    let ran = play_seconds(app) + RESEARCH_RUN_UNITS * unit;
    play_to(app, ran);
    let PlayerResearch {
        progress,
        head_banked,
        ..
    } = research_books(app);
    let banked = head_banked.get(&pack).copied().unwrap_or(0.0);
    let ran_units = progress
        .get(&nodes[0])
        .and_then(|lines| lines.get(&pack))
        .copied();
    assert!(
        ran_units == Some(1) && banked > 0.0 && banked < unit,
        "the head runs one whole unit and banks part of the next: {progress:?}, {banked}"
    );
    research_command(
        app,
        ResearchCommand::Move {
            node: nodes[2].clone(),
            to: ResearchMoveType::First,
        },
    );
    let moved = research_books(app)
        .head_banked
        .get(&pack)
        .copied()
        .unwrap_or(0.0);
    assert!(
        moved < banked,
        "a head change drops the banked time: {moved} after {banked}"
    );
    research_command(
        app,
        ResearchCommand::Cancel {
            node: nodes[0].clone(),
        },
    );
    let PlayerResearch {
        queue, progress, ..
    } = research_books(app);
    assert_eq!(queue, [nodes[2].clone(), nodes[1].clone()]);
    assert_eq!(
        progress.get(&nodes[0]).and_then(|lines| lines.get(&pack)),
        Some(&1),
        "Cancel keeps the unit the old head ran"
    );
}

/// Units of the first queued node the player runs before the move.
const RESEARCH_RUN_UNITS: f64 = 1.25;

/// The play clocks the controlled-station branch saves at, each at the
/// earliest. The first lands while its start station's miner holds its
/// beam on a carved rock mid-job. The miner's hull first touches the rock
/// at about 36.6 s: the first save's compare ends before it, the second's
/// spans it, and the last two save while the miner touches the rock, so its
/// pairs, their manifolds and their warm-start impulses cross the save.
const STATION_SAVES: [f64; 4] = [30.0, 36.1, 45.0, 60.0];

/// Whether a ship holds a MINE order's beam on its rock: the order in its
/// Hold leg and a mining section held.
fn mining_mid_job(app: &mut App) -> bool {
    let world = app.world_mut();
    let holding: Vec<Entity> = world
        .query::<(Entity, &ShipMining)>()
        .iter(world)
        .filter(|(_, mining)| mining.phase == ShipMiningPhaseType::Hold)
        .map(|(ship, _)| ship)
        .collect();
    world
        .query::<(&ChildOf, &MiningSectionHeld)>()
        .iter(world)
        .any(|(ChildOf(ship), held)| held.0 && holding.contains(ship))
}

/// Whether a ship with a MINE order touches another body.
fn miner_touching(app: &mut App) -> bool {
    let world = app.world_mut();
    let miners: Vec<Entity> = world
        .query_filtered::<Entity, With<ShipMining>>()
        .iter(world)
        .collect();
    let graph = world.resource::<ContactGraph>();
    graph
        .active_pairs()
        .iter()
        .chain(graph.sleeping_pairs())
        .any(|pair| {
            pair.is_touching()
                && [pair.body1, pair.body2]
                    .iter()
                    .flatten()
                    .any(|body| miners.contains(body))
        })
}

/// Write the leave save of the paused `app` and return the play clock it
/// saved at.
///
/// The real clock holds still while the save writes. The music counts its
/// gaps, fades, duck and place in the song on the real clock, as it plays on
/// in the pause menu, and the save copies them on the frame it snapshots the
/// world. A world that ran its real clock through the frames the write
/// takes would stand that many real seconds past its own save, a count set
/// by the disk and no state a Load can carry.
fn leave_save(app: &mut App) -> f64 {
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
    let saved_before = session_saved(app).unwrap_or(0);
    app.world_mut()
        .resource_mut::<WorldSaveSession>()
        .request_leave()
        .expect("no leave save is live");
    update_until(app, "the leave save", |app| {
        if let Some(LeaveSaveType::Failed(reason)) =
            app.world().resource::<WorldSaveSession>().leave_save()
        {
            panic!("the leave save failed: {reason}");
        }
        session_saved(app).is_some_and(|generation| generation > saved_before)
    });
    app.insert_resource(TimeUpdateStrategy::ManualDuration(STEP));
    play_seconds(app)
}

/// Branch A: a New Game with live play, a leave save copied to `loads`, and
/// more play past it. Every input lands on a fixed play clock, so two runs
/// of it see the same inputs on the same fixed tick.
fn branch_a(worlds: &Path, loads: &Path) -> BranchA {
    let mut a = boot();
    new_game(&mut a, worlds);
    update_until(&mut a, "the armed world and its board", |app| {
        armed(app) && player(app).is_some() && start_board_posted(app)
    });
    play_to(&mut a, 4.0);
    start_live_play(&mut a);
    stage_interface(&mut a);
    play_to(&mut a, 11.0);
    fire_encounter(&mut a);
    // The save catches the completed objective 4.2 s on, in its fade above
    // the take's two stacks.
    play_to(&mut a, 15.8);
    post_notice(&mut a, HudNotice::objective_done("Continuity done"));
    play_to(&mut a, 19.0);
    report_take(&mut a);
    play_to(&mut a, 19.5);
    charge_dwell(&mut a);
    play_to(&mut a, 20.0);
    eprintln!("continuity A before the save: {}", census(&mut a));
    pause(&mut a, true);
    let (lines, alpha, dwelling) = live_hud(&mut a);
    eprintln!(
        "continuity A at the save: notice lines {lines:?}, the done line at alpha {alpha}, \
         dwell charging {dwelling}"
    );
    assert!(
        matches!(lines.as_slice(), [
            HudNoticeLineType::Text { kind: HudNoticeType::ObjectiveDone, text, .. },
            HudNoticeLineType::Pickup(a),
            HudNoticeLineType::Pickup(b),
        ] if text == "CONTINUITY DONE" && (a.amount, a.hold_total, b.amount, b.hold_total) == (4, 16, 1, 6))
            && alpha > 0.0
            && alpha < 1.0
            && dwelling,
        "the save catches the done line in its fade over two pickup lines and a charging dwell"
    );
    let saved_at = leave_save(&mut a);
    copy_world(&worlds.join("continuity"), &loads.join("continuity"));
    a.world_mut()
        .resource_mut::<NextState<PauseStates>>()
        .set(PauseStates::Unpaused);
    update_until(&mut a, "the first tick past the save", |app| {
        play_seconds(app) > saved_at
    });
    assert_eq!(play_seconds(&a), saved_at + STEP.as_secs_f64());
    let first = digest(a.world_mut());
    let column = first
        .iter()
        .find(|(key, _)| key.starts_with("@resource") && key.contains("HudNoticeColumn"))
        .map(|(_, value)| value.clone());
    assert!(
        column
            .as_deref()
            .is_some_and(|lines| lines.contains("CONTINUITY DONE")),
        "the digest reads the notice column one tick past the save: {column:?}"
    );
    play(&mut a, PLAY_AFTER);
    pause(&mut a, true);
    let target = play_seconds(&a);
    eprintln!("continuity A at the compare: {}", census(&mut a));
    let digest = digest(a.world_mut());
    BranchA {
        saved_at,
        target,
        first,
        digest,
        research: None,
    }
}

/// Branch B: a fresh shipped app that loads the copy of A's save through
/// the production Load path and plays to A's compare clock. Returns the
/// world one tick past the save and at the compare, and the app, paused.
fn branch_b(
    loads: &Path,
    a: &BranchA,
) -> (BTreeMap<String, String>, BTreeMap<String, String>, App) {
    branch_b_with(loads, a, |_| {})
}

/// [`branch_b`], with `at_first` run on the world one tick past the save.
fn branch_b_with(
    loads: &Path,
    a: &BranchA,
    at_first: impl FnOnce(&App),
) -> (BTreeMap<String, String>, BTreeMap<String, String>, App) {
    // Its own copy: the loaded world saves into its folder as it plays.
    let own = tempfile::tempdir().unwrap();
    copy_world(&loads.join("continuity"), &own.path().join("continuity"));
    let mut b = boot();
    load_game(&mut b, own.path(), "continuity");
    update_until(&mut b, "the loaded world playing", |app| {
        armed(app) && player(app).is_some() && play_seconds(app) > a.saved_at
    });
    assert_eq!(
        play_seconds(&b),
        a.saved_at + STEP.as_secs_f64(),
        "the Load plays on from the saved tick"
    );
    let first = digest(b.world_mut());
    at_first(&b);
    // The pause takes one more tick, as it did in A.
    let last = a.target - STEP.as_secs_f64();
    update_until(&mut b, "the compare clock", |app| play_seconds(app) >= last);
    pause(&mut b, true);
    assert_eq!(
        play_seconds(&b),
        a.target,
        "both branches stop on the same fixed tick"
    );
    eprintln!("continuity B at the compare: {}", census(&mut b));
    let digest = digest(b.world_mut());
    (first, digest, b)
}

fn write_report(name: &str, text: &str) -> PathBuf {
    std::fs::create_dir_all(report_dir()).unwrap();
    let path = report_dir().join(name);
    std::fs::write(&path, text).unwrap();
    path
}

fn set_env(root: &Path) {
    // This binary's tests run one at a time (`--test-threads 1` is not
    // needed: each test sets the same asset root and seed, and the config
    // root is read once at boot).
    std::env::set_var(nova_assets::storage::CONFIG_ROOT_ENV, root);
    std::env::set_var(
        "BEVY_ASSET_ROOT",
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."),
    );
    std::env::set_var("NOVA_SEED", "7");
}

#[test]
fn a_loaded_save_plays_on_exactly_as_the_world_that_never_exited() {
    let root = tempfile::tempdir().unwrap();
    set_env(root.path());
    let worlds = root.path().join("worlds");
    let loads = root.path().join("loads");

    let a = branch_a(&worlds, &loads);

    let (first_b, digest_b, _) = branch_b(&loads, &a);
    // `CONTINUITY_DUMP=<text>`: both worlds' whole record one tick past the
    // save, for every key that holds the text.
    if let Ok(filter) = std::env::var("CONTINUITY_DUMP") {
        for (name, digest) in [("a-first.txt", &a.first), ("b-first.txt", &first_b)] {
            let text: String = digest
                .iter()
                .filter(|(key, _)| key.contains(&filter))
                .map(|(key, value)| format!("{key}\n  {value}\n"))
                .collect();
            write_report(name, &text);
        }
    }
    let (first_count, first_text) = diff(&a.first, &first_b);
    let first_path = write_report("first-tick.txt", &first_text);
    eprintln!(
        "continuity: {first_count} of {} keys differ one tick past the save; {}",
        a.first.len(),
        first_path.display()
    );
    if std::env::var_os("CONTINUITY_CONTROL").is_some() {
        // Two Loads of one save: what differs between them is what the
        // Load path itself does not hold fixed.
        let (first_c, digest_c, _) = branch_b(&loads, &a);
        let (count, text) = diff(&first_b, &first_c);
        write_report("control-first-tick.txt", &text);
        eprintln!("control: {count} keys differ between two Loads one tick on");
        let (count, text) = diff(&digest_b, &digest_c);
        write_report("control.txt", &text);
        eprintln!("control: {count} keys differ between two Loads {PLAY_AFTER} ticks on");
    }
    let (count, text) = diff(&a.digest, &digest_b);
    let path = write_report("diff.txt", &text);
    // A difference on the first tick is state the Load did not carry, even
    // when the world later settles onto the same values.
    assert!(
        first_count == 0,
        "{first_count} of {} keys differ one tick past the save; diff in {}:\n{}",
        a.first.len(),
        first_path.display(),
        first_text.lines().take(60).collect::<Vec<_>>().join("\n")
    );
    assert!(
        count == 0,
        "{count} of {} keys differ after the Load; diff in {}:\n{}",
        a.digest.len(),
        path.display(),
        text.lines().take(60).collect::<Vec<_>>().join("\n")
    );
}

/// The controlled root's generated id, with the chase camera's anchor
/// against the root's own.
fn control_view(app: &mut App) -> (Option<GeneratedBodyId>, Vec3, Vec3) {
    let root = player(app).expect("one root holds the control");
    let id = app.world().get::<GeneratedBodyId>(root).cloned();
    let anchor = app
        .world_mut()
        .query::<&ChaseCameraInput>()
        .single(app.world())
        .expect("the player has one chase camera")
        .anchor_pos;
    let at = live_structure_anchor(
        app.world().get::<Transform>(root).unwrap(),
        app.world().get::<ComputedCenterOfMass>(root),
    );
    (id, anchor, at)
}

/// The live start station of the session.
fn start_station(app: &mut App) -> Entity {
    let start_id = app.world().resource::<OpenWorldSession>().start.id.clone();
    app.world_mut()
        .query_filtered::<(Entity, &GeneratedBodyId), With<StationMarker>>()
        .iter(app.world())
        .find(|(_, id)| **id == start_id)
        .map(|(entity, _)| entity)
        .expect("the start station is live")
}

/// The name branch A gives the station it owns.
const STATION_NAME: &str = "Home port";
/// The name branch A gives the ship it leaves at the station.
const SHIP_NAME: &str = "Kestrel";

/// Branch A of a docked save: a New Game docked at its start station, with
/// `station` the station made the player's, the control switched onto it,
/// the station and the ship renamed, research queued, moved and cancelled
/// from the controlled station's hold ([`queue_research`]) and the station pushed off its post,
/// then a leave save at each of `saves` seconds of play or the first tick
/// after, made while the ship is still docked (with `station`, the first
/// while a miner holds its beam on its rock and the rest while the miner
/// touches another body), each copied to its own folder under `loads`
/// and followed by `PLAY_AFTER` ticks of play. Each save comes with that
/// folder.
fn branch_a_docked(
    worlds: &Path,
    loads: &Path,
    station: bool,
    saves: &[f64],
) -> Vec<(BranchA, PathBuf)> {
    let mut a = boot();
    new_game(&mut a, worlds);
    update_until(&mut a, "the armed world and its board", |app| {
        armed(app) && player(app).is_some() && start_board_posted(app)
    });
    play_to(&mut a, 4.0);
    let ship = player(&mut a).unwrap();
    if station {
        let start = start_station(&mut a);
        // A New Game starts docked at its start station, so the Switch rule
        // holds. Disclosed fixture state: the buy's world change
        // (`owned_station`); the price and the sale are the Stations pane's
        // tests'.
        a.world_mut().entity_mut(start).insert(owned_station());
        a.update();
        a.world_mut()
            .resource_mut::<Messages<ShipSwitchCommand>>()
            .write(ShipSwitchCommand { target: start });
        play_to(&mut a, 5.0);
        assert_eq!(
            player(&mut a),
            Some(start),
            "the Switch hands the control to the start station"
        );
        // The player names the station and the ship it left; the Load
        // gives both names back.
        for (target, name) in [(start, STATION_NAME), (ship, SHIP_NAME)] {
            a.world_mut()
                .resource_mut::<Messages<HullRenameCommand>>()
                .write(HullRenameCommand {
                    target: HullRenameTargetType::Live(target),
                    name: name.to_string(),
                });
        }
        a.update();
        for (root, name) in [(start, STATION_NAME), (ship, SHIP_NAME)] {
            assert_eq!(
                a.world().get::<Name>(root).map(Name::as_str),
                Some(name),
                "Rename names the station and the ship"
            );
        }
        queue_research(&mut a, start);
        // The keeper stands down on a controlled station: the push carries
        // the docked pair on, and the save holds it mid-drift.
        let drift = a.world().get::<LinearVelocity>(start).unwrap().0 + Vec3::new(0.0, 0.0, 0.3);
        for root in [start, ship] {
            a.world_mut().entity_mut(root).insert(LinearVelocity(drift));
        }
    }
    saves
        .iter()
        .enumerate()
        .map(|(index, &earliest)| {
            if index > 0 {
                // The last compare left the world paused.
                a.world_mut()
                    .resource_mut::<NextState<PauseStates>>()
                    .set(PauseStates::Unpaused);
            }
            let save_at = (play_seconds(&a) + 1.0).max(earliest);
            let folder = loads.join(format!("save-{index}"));
            let branch = save_docked(&mut a, worlds, &folder, station, index, save_at, ship);
            (branch, folder)
        })
        .collect()
}

/// Play `a` on to `save_at`, make a leave save there, copy it to `loads`
/// and read the world one tick and `PLAY_AFTER` ticks past it.
fn save_docked(
    a: &mut App,
    worlds: &Path,
    loads: &Path,
    station: bool,
    index: usize,
    save_at: f64,
    ship: Entity,
) -> BranchA {
    play_to(a, save_at);
    if station {
        if index == 0 {
            assert!(
                mining_mid_job(a),
                "the first save lands while a miner holds its beam on its rock"
            );
        } else {
            assert!(
                miner_touching(a),
                "the save at {save_at} s lands while the miner touches another body"
            );
        }
        let start_id = a.world().resource::<OpenWorldSession>().start.id.clone();
        let (id, anchor, at) = control_view(a);
        assert!(
            id.as_ref() == Some(&start_id) && anchor.distance(at) < 1e-3,
            "the start station holds the control and the camera orbits it: {id:?}, anchor \
             {anchor} against {at}"
        );
    }
    assert!(
        a.world().get::<DockedShip>(ship).is_some(),
        "the ship is still docked at the save"
    );
    pause(a, true);
    let saved_at = leave_save(a);
    copy_world(&worlds.join("continuity"), &loads.join("continuity"));
    a.world_mut()
        .resource_mut::<NextState<PauseStates>>()
        .set(PauseStates::Unpaused);
    update_until(a, "the first tick past the save", |app| {
        play_seconds(app) > saved_at
    });
    assert_eq!(play_seconds(a), saved_at + STEP.as_secs_f64());
    let first = digest(a.world_mut());
    let research = station.then(|| research_books(a));
    play(a, PLAY_AFTER);
    pause(a, true);
    let target = play_seconds(a);
    let digest = digest(a.world_mut());
    BranchA {
        saved_at,
        target,
        first,
        digest,
        research,
    }
}

/// Both branches of a docked save match whole, one tick past the save and
/// at the compare, and the digest reads the dock joint itself: its bodies,
/// anchors, bases and compliance on `FixedJoint`, and the joint type
/// `JointComponentId` names.
fn assert_docked_match(
    name: &str,
    a: &BranchA,
    first_b: &BTreeMap<String, String>,
    digest_b: &BTreeMap<String, String>,
) {
    // `CONTINUITY_DUMP=<text>`: both worlds' whole record one tick past the
    // save, for every key that holds the text.
    if let Ok(filter) = std::env::var("CONTINUITY_DUMP") {
        for (side, digest) in [("a", &a.first), ("b", first_b)] {
            let text: String = digest
                .iter()
                .filter(|(key, _)| key.contains(&filter))
                .map(|(key, value)| format!("{key}\n  {value}\n"))
                .collect();
            write_report(&format!("{name}-{side}-first.txt"), &text);
        }
    }
    let mut failures = Vec::new();
    for (tick, a_digest, b_digest, file) in [
        (
            "one tick past the save",
            &a.first,
            first_b,
            format!("{name}-first-tick.txt"),
        ),
        (
            "at the compare",
            &a.digest,
            digest_b,
            format!("{name}-diff.txt"),
        ),
    ] {
        let docks = |part: &str| -> Vec<&String> {
            a_digest
                .iter()
                .filter(|(key, _)| key.starts_with("'Docking Connection'") && key.ends_with(part))
                .map(|(_, value)| value)
                .collect()
        };
        let (joints, types) = (docks("::FixedJoint"), docks("::JointComponentId"));
        assert!(
            !joints.is_empty()
                && joints.len() == types.len()
                && types.iter().all(|named| named.contains("FixedJoint")),
            "the digest reads every dock joint and the joint type it holds {tick}: {joints:?}, \
             {types:?}"
        );
        let (count, text) = diff(a_digest, b_digest);
        let path = write_report(&file, &text);
        eprintln!(
            "continuity {name}: {count} of {} keys differ {tick}; {}",
            a_digest.len(),
            path.display()
        );
        if count > 0 {
            failures.push(format!(
                "{count} of {} keys differ {tick} after a docked Load; diff in {}:\n{}",
                a_digest.len(),
                path.display(),
                text.lines().take(60).collect::<Vec<_>>().join("\n")
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_load_missing_a_live_collider_query_refuses_before_advancing_play() {
    use nova_world_base::prelude::WorldResumeRefused;

    let root = tempfile::tempdir().unwrap();
    let mut a = boot();
    new_game(&mut a, root.path());
    update_until(&mut a, "the armed world and its board", |app| {
        armed(app) && player(app).is_some() && start_board_posted(app)
    });
    play_to(&mut a, 4.0);
    pause(&mut a, true);
    let saved_at = leave_save(&mut a);
    drop(a);

    let mut b = boot();
    load_game_with(&mut b, root.path(), "continuity", |state| {
        // The serialized fields are well formed. Coverage is only knowable
        // once the live geometry and its child paths have been rebuilt.
        assert!(state.collider_queries.rows.pop().is_some());
    });
    update_until(&mut b, "the incomplete checkpoint refusal", |app| {
        app.world().contains_resource::<WorldResumeRefused>()
    });
    let refusal = b.world().resource::<WorldResumeRefused>();
    assert!(refusal.reason.contains("has no saved row"), "{refusal:?}");
    assert_eq!(play_seconds(&b), saved_at);
}

/// A player who opens a world and leaves it at once pauses it before its first
/// tick. The world's stations stand unticked then, and the leave still saves.
#[test]
fn a_load_left_before_its_first_tick_still_saves_and_opens_again() {
    let root = tempfile::tempdir().unwrap();
    set_env(root.path());
    let mut a = boot();
    new_game(&mut a, root.path());
    update_until(&mut a, "the first save", |app| session_saved(app).is_some());
    drop(a);

    let mut b = boot();
    load_game(&mut b, root.path(), "continuity");
    pause(&mut b, true);
    update_until(&mut b, "the resumed world", |app| {
        armed(app)
            && player(app).is_some()
            && !ClockFreeze::is_resuming(app.world().get_resource::<ClockFreeze>())
    });
    let opened_at = play_seconds(&b);
    let left_at = leave_save(&mut b);
    assert_eq!(left_at, opened_at, "the leave saves the world unticked");
    drop(b);

    let mut c = boot();
    load_game(&mut c, root.path(), "continuity");
    play_to(&mut c, left_at + 2.0);
    let start = start_station(&mut c);
    assert!(
        c.world().get::<StationPost>(start).is_some(),
        "the start station holds its post once the world runs"
    );
}

#[test]
fn a_loaded_docked_save_plays_on_exactly_as_the_world_that_never_exited() {
    let root = tempfile::tempdir().unwrap();
    set_env(root.path());
    let worlds = root.path().join("worlds");
    let loads = root.path().join("loads");

    let [(a, folder)] = <[_; 1]>::try_from(branch_a_docked(&worlds, &loads, false, &[6.0]))
        .unwrap_or_else(|_| unreachable!("one save"));
    let (first_b, digest_b, _) = branch_b(&folder, &a);
    assert_docked_match("docked", &a, &first_b, &digest_b);
}

#[test]
fn a_loaded_save_keeps_the_controlled_station_drifting_and_its_research_queue() {
    let root = tempfile::tempdir().unwrap();
    set_env(root.path());
    let worlds = root.path().join("worlds");
    let loads = root.path().join("loads");

    for (a, folder) in branch_a_docked(&worlds, &loads, true, &STATION_SAVES) {
        let research = a
            .research
            .clone()
            .expect("the station branch queues research");
        let (first_b, digest_b, mut b) = branch_b_with(&folder, &a, |b| {
            assert_eq!(
                research_books(b),
                research,
                "the Load gives the same done set, queue order, kept units, banked seconds and \
                 settle clock one tick on"
            );
        });
        let start_id = b.world().resource::<OpenWorldSession>().start.id.clone();
        let (id, anchor, at) = control_view(&mut b);
        assert!(
            id.as_ref() == Some(&start_id) && anchor.distance(at) < 1e-3,
            "the Load gives the control back on the start station and the camera orbits it: \
             {id:?}, anchor {anchor} against {at}"
        );
        let start = start_station(&mut b);
        let mut roots = b
            .world_mut()
            .query_filtered::<&Name, With<SpaceshipRootMarker>>();
        let names: Vec<String> = roots.iter(b.world()).map(ToString::to_string).collect();
        assert_eq!(
            b.world().get::<Name>(start).map(Name::as_str),
            Some(STATION_NAME),
            "the Load gives the station its new name"
        );
        assert!(
            names.iter().any(|name| name == SHIP_NAME),
            "the Load gives the ship its new name: {names:?}"
        );
        // The world B played is dropped before the next Load boots.
        drop(b);
        assert_docked_match(
            &format!("station-{:.1}s", a.saved_at),
            &a,
            &first_b,
            &digest_b,
        );
    }
}

/// The count of `pack` in the hold of `hull`.
fn packs_in(app: &App, hull: Entity, pack: &ItemDesignId) -> u32 {
    app.world().get::<ShipInventory>(hull).unwrap().count(pack)
}

/// The player's research and the count of `pack` in the controlled hold.
fn research_and_packs(app: &mut App, pack: &ItemDesignId) -> (PlayerResearch, u32) {
    let me = player(app).expect("the player controls a hull");
    (research_books(app), packs_in(app, me, pack))
}

/// Disclosed fixture state: `count` of `pack` added to the hold of `hull`.
fn give_packs(app: &mut App, hull: Entity, pack: &ItemDesignId, count: u32) {
    app.world_mut()
        .resource_scope(|world, items: Mut<GameItems>| {
            world
                .get_mut::<ShipInventory>(hull)
                .unwrap()
                .add(&items, pack, count);
        });
}

/// A node the player is ready for that takes one `pack` a unit, and the
/// play seconds of its unit.
fn one_pack_node(app: &App, pack: &ItemDesignId) -> (ResearchNodeDesignId, f64) {
    let research = research_books(app);
    let held = research.held();
    let tree = app.world().resource::<GameResearchTree>();
    let node = tree
        .iter()
        .find(|node| {
            !held.contains(&node.id)
                && node.needs.iter().all(|need| held.contains(need))
                && node.costs.len() == 1
                && node.costs[0].item == *pack
        })
        .expect("the player is ready for a node of one pack a unit");
    (
        node.id.clone(),
        f64::from(node.costs[0].duration_secs) * research.time_scale(tree),
    )
}

#[test]
fn research_runs_undocked_with_no_owned_station_and_a_load_banks_no_unpaid_time() {
    let root = tempfile::tempdir().unwrap();
    set_env(root.path());
    let worlds = root.path().join("worlds");
    let loads = root.path().join("loads");
    let pack = ItemDesignId::from("base/ResearchPack");

    let mut a = boot();
    new_game(&mut a, &worlds);
    update_until(&mut a, "the armed world", |app| {
        armed(app) && player(app).is_some()
    });
    play_to(&mut a, 2.0);
    let me = player(&mut a).unwrap();
    a.world_mut().trigger(DockingReleaseRequest { entity: me });
    play(&mut a, 120);
    let owned = a
        .world_mut()
        .query_filtered::<(), With<OwnedStationMarker>>()
        .iter(a.world())
        .count();
    assert!(
        a.world().get::<DockedShip>(me).is_none()
            && owned == 0
            && a.world().resource::<StationLedgers>().is_empty(),
        "the player flies undocked and owns no station"
    );

    let (id, unit) = one_pack_node(&a, &pack);
    give_packs(&mut a, me, &pack, 2);

    // The interface holds the play clock: the queue takes the press and
    // banks nothing until it closes.
    pause(&mut a, true);
    let opened = play_seconds(&a);
    research_command(&mut a, ResearchCommand::Research { node: id.clone() });
    play(&mut a, 30);
    let (research, packs) = research_and_packs(&mut a, &pack);
    let line_units = |research: &PlayerResearch, id: &ResearchNodeDesignId| {
        research
            .progress
            .get(id)
            .and_then(|lines| lines.get(&pack))
            .copied()
    };
    let line_banked =
        |research: &PlayerResearch| research.head_banked.get(&pack).copied().unwrap_or(0.0);
    assert!(
        research.queue == [id.clone()]
            && line_banked(&research) == 0.0
            && play_seconds(&a) == opened
            && packs == 2,
        "Research queues from the open interface and banks no time: {research:?}, {packs} packs"
    );
    pause(&mut a, false);
    let started = play_seconds(&a);
    play_to(&mut a, started + 1.5 * unit);
    let (research, packs) = research_and_packs(&mut a, &pack);
    assert!(
        line_units(&research, &id) == Some(1) && packs == 1 && line_banked(&research) > 0.0,
        "after the interface closes the head runs a unit on the play clock and pays one pack \
         from the controlled hold: {research:?}, {packs} packs"
    );

    pause(&mut a, true);
    let saved_at = leave_save(&mut a);
    copy_world(&worlds.join("continuity"), &loads.join("continuity"));
    let (saved, saved_packs) = research_and_packs(&mut a, &pack);
    assert_eq!(
        saved.settled_at, saved_at,
        "the save holds the settle clock"
    );
    a.world_mut()
        .resource_mut::<NextState<PauseStates>>()
        .set(PauseStates::Unpaused);
    play_to(&mut a, saved_at + 2.0 * unit);
    pause(&mut a, true);
    let compare = play_seconds(&a);
    let (after_a, packs_a) = research_and_packs(&mut a, &pack);
    assert!(
        line_units(&after_a, &id) == Some(2) && packs_a == 0 && line_banked(&after_a) == 0.0,
        "the second unit pays the last pack, then the head waits and banks nothing: \
         {after_a:?}, {packs_a} packs"
    );

    let own = tempfile::tempdir().unwrap();
    copy_world(&loads.join("continuity"), &own.path().join("continuity"));
    let mut b = boot();
    load_game(&mut b, own.path(), "continuity");
    update_until(&mut b, "the loaded world playing", |app| {
        armed(app) && player(app).is_some() && play_seconds(app) > saved_at
    });
    let (loaded, loaded_packs) = research_and_packs(&mut b, &pack);
    assert!(
        loaded.queue == saved.queue
            && loaded.progress == saved.progress
            && loaded_packs == saved_packs
            && loaded.settled_at == play_seconds(&b)
            && line_banked(&loaded) == line_banked(&saved) + STEP.as_secs_f64(),
        "the Load banks one tick past the save, no more: {saved:?} saved, {loaded:?} loaded"
    );
    // The pause takes one more tick, as it did in A.
    let last = compare - STEP.as_secs_f64();
    update_until(&mut b, "the compare clock", |app| play_seconds(app) >= last);
    pause(&mut b, true);
    assert_eq!(play_seconds(&b), compare);
    assert_eq!(
        research_and_packs(&mut b, &pack),
        (after_a, packs_a),
        "the loaded world researches and pays as the world that never exited"
    );
}

#[test]
fn a_switch_keeps_research_progress_and_the_next_unit_pays_from_the_new_controlled_hold() {
    let root = tempfile::tempdir().unwrap();
    set_env(root.path());
    let worlds = root.path().join("worlds");
    let pack = ItemDesignId::from("base/ResearchPack");

    let mut a = boot();
    new_game(&mut a, &worlds);
    update_until(&mut a, "the armed world", |app| {
        armed(app) && player(app).is_some()
    });
    play_to(&mut a, 4.0);
    let ship = player(&mut a).unwrap();
    let start = start_station(&mut a);
    // A New Game starts docked at its start station, so the Switch rule
    // holds. Disclosed fixture state: the buy's world change
    // (`owned_station`).
    a.world_mut().entity_mut(start).insert(owned_station());
    a.update();
    let (id, unit) = one_pack_node(&a, &pack);
    give_packs(&mut a, ship, &pack, 2);
    give_packs(&mut a, start, &pack, 2);
    research_command(&mut a, ResearchCommand::Research { node: id.clone() });
    let started = play_seconds(&a);
    play_to(&mut a, started + 1.5 * unit);
    let line_units = |research: &PlayerResearch, id: &ResearchNodeDesignId| {
        research
            .progress
            .get(id)
            .and_then(|lines| lines.get(&pack))
            .copied()
    };
    let line_banked =
        |research: &PlayerResearch| research.head_banked.get(&pack).copied().unwrap_or(0.0);
    let before = research_books(&a);
    assert!(
        line_units(&before, &id) == Some(1)
            && line_banked(&before) > 0.0
            && packs_in(&a, ship, &pack) == 1
            && packs_in(&a, start, &pack) == 2,
        "the ship pays the first unit and the head banks part of the next: {before:?}"
    );

    a.world_mut()
        .resource_mut::<Messages<ShipSwitchCommand>>()
        .write(ShipSwitchCommand { target: start });
    update_until(&mut a, "the Switch onto the start station", |app| {
        player(app) == Some(start)
    });
    let switched = research_books(&a);
    assert!(
        switched.queue == before.queue
            && switched.progress == before.progress
            && line_banked(&switched) >= line_banked(&before)
            && packs_in(&a, ship, &pack) == 1
            && packs_in(&a, start, &pack) == 2,
        "the Switch keeps the queue, the units and the banked time and pays nothing: \
         {before:?} before, {switched:?} after"
    );

    let ends = play_seconds(&a) + unit - line_banked(&switched);
    play_to(&mut a, ends + 0.25 * unit);
    let after = research_books(&a);
    assert!(
        line_units(&after, &id) == Some(2)
            && packs_in(&a, ship, &pack) == 1
            && packs_in(&a, start, &pack) == 1,
        "the unit that ends after the Switch pays one pack from the start station's hold, \
         none from the ship's: {after:?}, ship {}, station {}",
        packs_in(&a, ship, &pack),
        packs_in(&a, start, &pack)
    );
}

/// The Ships table's rows by name, each with the words its cells show, read
/// with the interface open on the Ships pane, by name order. The interface
/// closes again after the read.
fn ships_rows(app: &mut App) -> Vec<(String, Vec<String>)> {
    *app.world_mut()
        .resource_mut::<nova_interface::pane::InterfacePaneType>() =
        nova_interface::pane::InterfacePaneType::Ships;
    app.world_mut()
        .resource_mut::<NextState<PauseStates>>()
        .set(PauseStates::Interface);
    play(app, 10);
    let world = app.world_mut();
    let rows: Vec<(Entity, String)> = world
        .query::<(Entity, &Name)>()
        .iter(world)
        .filter_map(|(row, name)| {
            name.as_str()
                .strip_prefix(nova_interface::ships::SHIPS_ROW_PREFIX)
                .map(|name| (row, name.to_string()))
        })
        .collect();
    let mut read: Vec<(String, Vec<String>)> = rows
        .into_iter()
        .map(|(row, name)| {
            let mut words = Vec::new();
            let mut stack = vec![row];
            while let Some(at) = stack.pop() {
                let at = world.entity(at);
                if let Some(text) = at.get::<Text>() {
                    words.push(text.0.clone());
                }
                if let Some(children) = at.get::<Children>() {
                    stack.extend(children.iter());
                }
            }
            (name, words)
        })
        .collect();
    read.sort();
    pause(app, false);
    read
}

/// The names of the rows in `rows` whose state reads PLAYER.
fn player_rows(rows: &[(String, Vec<String>)]) -> Vec<&str> {
    rows.iter()
        .filter(|(_, words)| words.iter().any(|word| word == "PLAYER"))
        .map(|(name, _)| name.as_str())
        .collect()
}

/// The count of rows in `rows` named `name`.
fn rows_named(rows: &[(String, Vec<String>)], name: &str) -> usize {
    rows.iter().filter(|(each, _)| each == name).count()
}

/// The name of the live root `root`.
fn root_name(app: &App, root: Entity) -> String {
    app.world()
        .get::<Name>(root)
        .map(ToString::to_string)
        .expect("the root has a name")
}

/// Whether the start station `start` is owned and holds `ship` on its books
/// under `assignment`.
fn station_keeps(app: &App, start: Entity, ship: Entity, assignment: &StationAssignment) -> bool {
    let start_id = app.world().get::<GeneratedBodyId>(start).unwrap();
    let ship_id = app.world().get::<GeneratedBodyId>(ship).unwrap();
    app.world().get::<OwnedStationMarker>(start).is_some()
        && app.world().get::<StationAssignment>(ship) == Some(assignment)
        && assignment.station == *start_id
        && app
            .world()
            .resource::<StationLedgers>()
            .get(start_id)
            .is_some_and(|ledger| ledger.workers.contains_key(ship_id))
}

#[test]
fn the_controlled_ship_shows_once_as_player_through_a_station_switch_a_retake_and_a_load() {
    let root = tempfile::tempdir().unwrap();
    set_env(root.path());
    let worlds = root.path().join("worlds");
    let loads = root.path().join("loads");

    let mut a = boot();
    new_game(&mut a, &worlds);
    update_until(&mut a, "the armed world", |app| {
        armed(app) && player(app).is_some()
    });
    play_to(&mut a, 4.0);
    let ship = player(&mut a).unwrap();
    let start = start_station(&mut a);
    // A New Game starts docked at its start station, so the Switch rule
    // holds. Disclosed fixture state: the buy's world change
    // (`owned_station`).
    a.world_mut().entity_mut(start).insert(owned_station());
    a.update();
    let (ship_name, station_name) = (root_name(&a, ship), root_name(&a, start));

    let rows = ships_rows(&mut a);
    assert!(
        player_rows(&rows) == [ship_name.as_str()]
            && rows_named(&rows, &ship_name) == 1
            && rows_named(&rows, &station_name) == 0,
        "before the Switch the controlled ship shows once as PLAYER and the station shows \
         no row: {rows:?}"
    );

    a.world_mut()
        .resource_mut::<Messages<ShipSwitchCommand>>()
        .write(ShipSwitchCommand { target: start });
    update_until(&mut a, "the Switch onto the start station", |app| {
        player(app) == Some(start)
    });
    let assignment = a
        .world()
        .get::<StationAssignment>(ship)
        .cloned()
        .expect("the ship left at the station works for it");
    let rows = ships_rows(&mut a);
    assert!(
        player_rows(&rows).is_empty()
            && rows_named(&rows, &ship_name) == 1
            && rows_named(&rows, &station_name) == 0
            && station_keeps(&a, start, ship, &assignment),
        "on the controlled station no row reads PLAYER, the station shows no row and the ship \
         shows once as its worker: {rows:?}"
    );

    a.world_mut()
        .resource_mut::<Messages<ShipSwitchCommand>>()
        .write(ShipSwitchCommand { target: ship });
    update_until(&mut a, "the Switch back onto the ship", |app| {
        player(app) == Some(ship)
    });
    let rows = ships_rows(&mut a);
    assert!(
        player_rows(&rows) == [ship_name.as_str()]
            && rows_named(&rows, &ship_name) == 1
            && rows_named(&rows, &station_name) == 0
            && station_keeps(&a, start, ship, &assignment),
        "the retaken ship's row reads PLAYER once, the station keeps it on its books under \
         the same assignment: {rows:?}"
    );

    pause(&mut a, true);
    leave_save(&mut a);
    copy_world(&worlds.join("continuity"), &loads.join("continuity"));
    drop(a);
    let mut b = boot();
    load_game(&mut b, &loads, "continuity");
    update_until(&mut b, "the loaded world playing", |app| {
        armed(app) && player(app).is_some()
    });
    play(&mut b, 4);
    let ship = player(&mut b).unwrap();
    let start = start_station(&mut b);
    let rows = ships_rows(&mut b);
    assert!(
        root_name(&b, ship) == ship_name
            && player_rows(&rows) == [ship_name.as_str()]
            && rows_named(&rows, &ship_name) == 1
            && rows_named(&rows, &station_name) == 0
            && station_keeps(&b, start, ship, &assignment),
        "after the Load the ship's row reads PLAYER once and the station keeps it on its \
         books under the same assignment: {rows:?}"
    );
}

#[test]
fn a_checkpoint_keeps_the_edited_inactive_hulls_codes_through_rebuild() {
    use nova_interface::hull::SectionCode;
    use nova_ship::prelude::{
        LostSectionRemoveRequest, SectionRebuildRequest, ShipDesignSections, ShipSectionCodes,
    };
    use nova_world_base::prelude::WorldResumeProgress;

    fn child(app: &App, hull: Entity, id: &str) -> Option<Entity> {
        app.world().get::<Children>(hull)?.iter().find(|&entity| {
            app.world()
                .get::<EntityId>(entity)
                .is_some_and(|each| each.0 == id)
        })
    }

    fn hull_by_id(app: &mut App, id: &EntityId) -> Option<Entity> {
        let world = app.world_mut();
        world
            .query_filtered::<(Entity, &EntityId), With<SpaceshipRootMarker>>()
            .iter(world)
            .find_map(|(entity, each)| (each.0 == id.0).then_some(entity))
    }

    let root = tempfile::tempdir().unwrap();
    set_env(root.path());
    let worlds = root.path().join("worlds");
    let mut a = boot();
    new_game(&mut a, &worlds);
    update_until(&mut a, "the armed world", |app| {
        armed(app) && player(app).is_some()
    });
    play_to(&mut a, 4.0);
    let ship = player(&mut a).unwrap();
    let start = start_station(&mut a);
    a.world_mut().entity_mut(start).insert(owned_station());

    let removed = "plate_0";
    let surviving = "plate_1";
    let lost = "plate_12";
    let codes = a.world().get::<ShipSectionCodes>(ship).unwrap();
    let surviving_code = codes.get(surviving).unwrap().to_string();
    let lost_code = codes.get(lost).unwrap().to_string();
    assert_eq!(codes.get(removed), Some("HULL-1"));
    // Disclose two lost tips, then apply the real permanent-removal edit to
    // only one. The other is still in the design for the rebuild observer.
    for id in [removed, lost] {
        let section = child(&a, ship, id).expect("the section starts present");
        a.world_mut().despawn(section);
    }
    a.world_mut().trigger(LostSectionRemoveRequest {
        entity: ship,
        section: removed.to_string(),
    });
    a.update();
    let design = a.world().get::<ShipDesignSections>(ship).unwrap();
    assert!(design.get(removed).is_none() && design.get(lost).is_some());
    let fresh = ShipSectionCodes::of(None, design);
    assert_ne!(fresh.get(surviving), Some(surviving_code.as_str()));
    assert_ne!(fresh.get(lost), Some(lost_code.as_str()));
    let held = a.world().get::<ShipSectionCodes>(ship).unwrap().clone();
    assert_eq!(held.get(removed), None);

    a.world_mut()
        .write_message(ShipSwitchCommand { target: start });
    update_until(&mut a, "control on the station", |app| {
        player(app) == Some(start)
    });
    let hull_id = a.world().get::<EntityId>(ship).unwrap().clone();
    pause(&mut a, true);
    leave_save(&mut a);
    drop(a);

    let mut b = boot();
    load_game(&mut b, &worlds, "continuity");
    update_until(&mut b, "the released station Load", |app| {
        armed(app)
            && player(app).is_some()
            && !app.world().contains_resource::<WorldResumeProgress>()
    });
    let ship = hull_by_id(&mut b, &hull_id).expect("the inactive hull kept its durable id");
    let station = start_station(&mut b);
    assert_eq!(player(&mut b), Some(station));
    assert_eq!(b.world().get::<ShipSectionCodes>(ship), Some(&held));
    assert!(child(&b, ship, lost).is_none());
    let fitted = child(&b, ship, surviving).unwrap();
    assert!(b.world().get::<SectionCode>(fitted).is_none());

    b.world_mut()
        .write_message(ShipSwitchCommand { target: ship });
    update_until(&mut b, "the Switch back to the edited hull", |app| {
        player(app) == Some(ship)
    });
    b.update();
    assert_eq!(
        b.world().get::<SectionCode>(fitted),
        Some(&SectionCode(surviving_code))
    );
    b.world_mut().trigger(SectionRebuildRequest {
        entity: ship,
        section: lost.to_string(),
    });
    b.update();
    let rebuilt = child(&b, ship, lost).expect("the lost section rebuilds");
    assert_eq!(
        b.world().get::<SectionCode>(rebuilt),
        Some(&SectionCode(lost_code))
    );
    assert!(child(&b, ship, removed).is_none());
}

/// Type `line` into the Command shell: its status and what it answers.
fn type_line(app: &mut App, line: &str) -> (CommandStatus, String) {
    let result = match resolve_command_line(line, command_shell_specs()) {
        CommandOutcome::Invoke(invocation) => {
            nova_console::prelude::execute(app.world_mut(), &invocation)
        }
        CommandOutcome::Answer(result) => panic!("`{line}` did not dispatch: {result:?}"),
    };
    eprintln!("> {line}: {:?} {}", result.status, result.detail);
    let rows = result.rows.iter().map(|row| row.text.as_str());
    (
        result.status,
        rows.fold(result.detail.clone(), |text, row| text + "\n" + row),
    )
}

/// Type `line`, which must run.
fn run_line(app: &mut App, line: &str) -> String {
    let (status, answer) = type_line(app, line);
    assert_eq!(status, CommandStatus::Ok, "`{line}`: {answer}");
    answer
}

/// Type `line`, which must be refused for `why` and leave every ship's pose,
/// velocity and dock as it was.
fn refuse_line(app: &mut App, line: &str, why: &str) {
    let ships = |app: &mut App| {
        let world = app.world_mut();
        world
            .query_filtered::<(Entity, Option<&DockedShip>), With<SpaceshipRootMarker>>()
            .iter(world)
            .map(|(ship, docked)| {
                (
                    ship,
                    HullPose::of(world, ship),
                    docked.map(|docked| docked.connection),
                )
            })
            .collect::<Vec<_>>()
    };
    let before = ships(app);
    let (status, answer) = type_line(app, line);
    assert_eq!(status, CommandStatus::Refused, "`{line}`: {answer}");
    assert!(answer.contains(why), "`{line}` says \"{why}\": {answer}");
    assert_eq!(ships(app), before, "`{line}` was refused and moved a ship");
}

fn durable_id(app: &App, entity: Entity) -> String {
    app.world()
        .get::<EntityId>(entity)
        .expect("a durable id")
        .0
        .clone()
}

/// The sector `at` (engine units) stands in, and that place as `teleport
/// <ship> to` takes it.
fn teleport_place(app: &App, at: Vec3) -> (SectorCoord, String) {
    let edge = app
        .world()
        .resource::<WorldConfig<NovaLayeredWorld>>()
        .sector_edge;
    let at = Meters3::from_engine(at);
    let coord = SectorCoord::containing(at, edge);
    let offset = at.0 - coord.centre(edge).0;
    (
        coord,
        format!("{} {} {} {}", coord.slug(), offset.x, offset.y, offset.z),
    )
}

/// The ids of the player ship's dock, when a real joint holds it: the ship,
/// its port, the hull it is docked at and that hull's port.
fn player_dock(app: &mut App) -> Option<[String; 4]> {
    let me = player(app)?;
    let connection = app.world().get::<DockedShip>(me)?.connection;
    let record = *app.world().get::<DockingConnection>(connection)?;
    let joint = app.world().get::<FixedJoint>(connection)?;
    let bodies = [joint.body1, joint.body2];
    assert!(
        bodies.contains(&record.first_ship) && bodies.contains(&record.second_ship),
        "the joint holds the docked hulls"
    );
    Some(
        [
            record.first_ship,
            record.first_section,
            record.second_ship,
            record.second_section,
        ]
        .map(|entity| durable_id(app, entity)),
    )
}

#[test]
fn typed_ship_edits_pay_normal_refit_costs_and_load_the_edited_hull() {
    use nova_gameplay::prelude::{Health, HealthApplyDamage, SectionMarker};

    fn section(app: &mut App, ship: Entity, id: &str) -> Option<Entity> {
        let world = app.world_mut();
        world
            .query_filtered::<(Entity, &ChildOf, &EntityId), With<SectionMarker>>()
            .iter(world)
            .find(|(_, parent, found)| parent.parent() == ship && found.0 == id)
            .map(|(entity, ..)| entity)
    }

    let root = tempfile::tempdir().unwrap();
    set_env(root.path());
    let worlds = root.path().join("worlds");
    let mut a = boot();
    new_game_as(&mut a, &worlds, 424242, "base/industrial");
    update_until(&mut a, "the armed world", |app| {
        armed(app) && player(app).is_some()
    });
    play_to(&mut a, 4.0);
    let me = player(&mut a).unwrap();
    let hull_id = durable_id(&a, me);
    let add = "section @player add plate_0 positive_x base/light_hull_section";
    refuse_line(&mut a, add, "cheats are not armed");
    run_line(&mut a, "cheats enable");
    let cargo = |app: &App, ship: Entity| {
        (
            app.world().get::<ShipInventory>(ship).unwrap().clone(),
            app.world().get::<ShipCredits>(ship).unwrap().0,
        )
    };
    let (before, balance) = cargo(&a, me);
    let report = run_line(&mut a, add);
    let id = report.split_whitespace().nth(1).unwrap().to_string();
    let added = section(&mut a, me, &id).expect("the add is mounted when it answers");
    let (paid, after) = cargo(&a, me);
    // A `.nova` section recipe charges its parts and no credits.
    assert_eq!(balance, after);
    for item in ["base/Frame", "base/Panel"] {
        let id = ItemDesignId::from(item);
        assert_eq!(before.count(&id) - paid.count(&id), 1);
    }
    refuse_line(&mut a, add, "Occupied");
    refuse_line(
        &mut a,
        &format!("section @player rebuild {id}"),
        "SectionNotLost",
    );
    assert_eq!(cargo(&a, me), (paid, after));

    // Fixture setup: a normal hit shears off the newly added leaf. The
    // terminal will not deal a severing hit to the controlled ship.
    a.world_mut().trigger(HealthApplyDamage {
        entity: added,
        source: None,
        amount: 100.0,
    });
    update_until(&mut a, "the hit section is gone", |app| {
        app.world().get_entity(added).is_err()
    });
    assert!(section(&mut a, me, &id).is_none());
    assert!(player_dock(&mut a).is_some());
    run_line(&mut a, "give @player base/Frame 1");
    let (before, balance) = cargo(&a, me);
    run_line(&mut a, &format!("section @player rebuild {id}"));
    let rebuilt = section(&mut a, me, &id).expect("the paid rebuild restores the lost id");
    assert_eq!(a.world().get::<Health>(rebuilt).unwrap().current, 60.0);
    let (paid, after) = cargo(&a, me);
    // A `.nova` section recipe charges its parts and no credits.
    assert_eq!(balance, after);
    for item in ["base/Frame", "base/Panel"] {
        let id = ItemDesignId::from(item);
        assert_eq!(before.count(&id) - paid.count(&id), 1);
    }
    refuse_line(&mut a, "ship @player destroy", "controlled hull");
    refuse_line(
        &mut a,
        "section @player damage bridge 1000",
        "must not sever",
    );
    run_line(&mut a, "section @player damage bridge 17");
    let bridge = section(&mut a, me, "bridge").unwrap();
    assert_eq!(a.world().get::<Health>(bridge).unwrap().current, 83.0);
    run_line(&mut a, "flight undock");
    play(&mut a, 60);
    let saved = cargo(&a, me);
    pause(&mut a, true);
    let saved_at = leave_save(&mut a);
    drop(a);

    let mut b = boot();
    load_game(&mut b, &worlds, "continuity");
    update_until(&mut b, "the edited world resumes", |app| {
        armed(app)
            && player(app).is_some()
            && !app
                .world()
                .contains_resource::<nova_world_base::prelude::ResumedWorld>()
            && play_seconds(app) > saved_at
    });
    let me = player(&mut b).unwrap();
    assert_eq!(durable_id(&b, me), hull_id);
    let rebuilt = section(&mut b, me, &id).unwrap();
    let bridge = section(&mut b, me, "bridge").unwrap();
    assert_eq!(b.world().get::<Health>(rebuilt).unwrap().current, 60.0);
    assert_eq!(b.world().get::<Health>(bridge).unwrap().current, 83.0);
    assert_eq!(cargo(&b, me), saved);
    assert!(b.world().resource::<RunCheats>().is_marked());
}

#[test]
fn typed_teleports_and_docks_obey_their_guards_and_a_load_keeps_the_dock() {
    let root = tempfile::tempdir().unwrap();
    set_env(root.path());
    let worlds = root.path().join("worlds");
    let loads = root.path().join("loads");

    let mut a = boot();
    new_game(&mut a, &worlds);
    update_until(&mut a, "the armed world", |app| {
        armed(app) && player(app).is_some()
    });
    play_to(&mut a, 4.0);
    let me = player(&mut a).unwrap();
    let my_id = durable_id(&a, me);
    let start = start_station(&mut a);
    let station = durable_id(&a, start);
    let home = a.world().resource::<CurrentSector>().0;
    assert_ne!(home, SectorCoord::ORIGIN, "the start is off the origin");
    let at = |app: &App, hull: Entity| HullPose::of(app.world(), hull).unwrap();
    let (_, at_station) = teleport_place(&a, at(&a, start).position);

    for line in [
        format!("teleport @player near {station}"),
        format!("teleport @player to {at_station}"),
        format!("dock @player {station}"),
        "undock @player".to_string(),
    ] {
        refuse_line(&mut a, &line, "cheats are not armed");
    }
    run_line(&mut a, "cheats enable");

    // A New Game starts docked at its start station.
    for line in [
        format!("teleport @player near {station}"),
        format!("teleport {my_id} to {at_station}"),
        format!("dock @player {station}"),
    ] {
        refuse_line(&mut a, &line, &format!("{my_id} is docked"));
    }
    refuse_line(
        &mut a,
        &format!("undock {station}"),
        "undock the ship docked",
    );
    run_line(&mut a, &format!("undock {my_id}"));
    assert_eq!(player_dock(&mut a), None);
    play(&mut a, 60);
    refuse_line(&mut a, "undock @player", "is not docked");

    let half = a
        .world()
        .resource::<WorldConfig<NovaLayeredWorld>>()
        .sector_edge
        .0
        / 2.0;
    let refusals = [
        (format!("{} {} 0 0", home.slug(), half), "is outside"),
        (format!("{} 0 {} 0", home.slug(), -half - 1.0), "is outside"),
        ("sector_900_0_0 0 0 0".to_string(), "is not loaded"),
        (at_station, "is in the way"),
    ];
    for (place, why) in refusals {
        refuse_line(&mut a, &format!("teleport @player to {place}"), why);
    }
    refuse_line(
        &mut a,
        &format!("teleport {station} near @player"),
        "does not move",
    );
    refuse_line(
        &mut a,
        &format!("teleport @player near {my_id}"),
        "is the ship to move",
    );

    // A neighbour cell, then back: `where` names the place to return to.
    let place = run_line(&mut a, "where @player");
    let place = place
        .lines()
        .find_map(|row| row.strip_prefix("TELEPORT ..... "))
        .expect("`where` names the place to teleport to")
        .to_string();
    assert!(place.starts_with(&home.slug()), "{place}");
    let left = at(&a, me).position;
    let away = home.offset(1, 0, 0);
    run_line(
        &mut a,
        &format!("teleport @player to {} -9000 6000 2500", away.slug()),
    );
    let there = at(&a, me);
    assert!(
        teleport_place(&a, there.position).0 == away
            && there.velocity == Vec3::ZERO
            && there.spin == Vec3::ZERO,
        "the ship is at rest in {away}: {there:?}"
    );
    play(&mut a, 30);
    assert_eq!(a.world().resource::<CurrentSector>().0, away);
    assert!(
        at(&a, me).position.distance(there.position) < 5.0,
        "the ship stays where it was put: {:?} off {there:?}",
        at(&a, me)
    );
    run_line(&mut a, &format!("teleport {my_id} to {place}"));
    assert!(
        at(&a, me).position.distance(left) < 0.2,
        "`where` leads back to the meter"
    );
    play(&mut a, 30);
    assert_eq!(a.world().resource::<CurrentSector>().0, home);

    // Beside a moving ship, matched and not docked. Disclosed fixture state:
    // the target's motion.
    let start = start_station(&mut a);
    let world = a.world_mut();
    let others: Vec<Entity> = world
        .query_filtered::<Entity, (
            With<SpaceshipRootMarker>,
            Without<StationMarker>,
            Without<PlayerSpaceshipMarker>,
            Without<DockedShip>,
        )>()
        .iter(world)
        .collect();
    let [other, third, ..] = others[..] else {
        panic!("two other ships fly: {others:?}");
    };
    let (other_id, third_id) = (durable_id(&a, other), durable_id(&a, third));
    let (drift, spin) = (Vec3::new(1.5, 0.0, -0.5), Vec3::Y * 0.02);
    a.world_mut()
        .entity_mut(other)
        .insert((LinearVelocity(drift), AngularVelocity(spin)));
    run_line(&mut a, &format!("teleport @player near {other_id}"));
    let (mine, theirs) = (at(&a, me), at(&a, other));
    let reach = |app: &App, hull| app.world().get::<HullEnvelopeRadius>(hull).unwrap().0;
    let gap = mine.centre().distance(theirs.centre()) - reach(&a, me) - reach(&a, other);
    assert!(
        (mine.velocity, mine.spin) == (drift, spin) && (gap - AI_FOLLOW_GAP).abs() < 0.1,
        "beside it, {gap} off, moving as it moves: {mine:?} off {theirs:?}"
    );
    assert_eq!(player_dock(&mut a), None);
    refuse_line(
        &mut a,
        &format!("dock {other_id} {third_id}"),
        "no save keeps a dock",
    );
    refuse_line(&mut a, &format!("dock {station} @player"), "does not move");
    // Disclosed fixture state: a pending berth, off again before a frame runs.
    let start_id = a.world().resource::<OpenWorldSession>().start.id.clone();
    a.world_mut().entity_mut(third).insert(StationBerth {
        station: start_id,
        purpose: StationBerthType::Start,
    });
    refuse_line(
        &mut a,
        &format!("teleport {third_id} near @player"),
        "waits for its berth",
    );
    a.world_mut().entity_mut(third).remove::<StationBerth>();
    run_line(&mut a, &format!("teleport {other_id} near @player"));

    run_line(&mut a, &format!("dock @player {station}"));
    let dock = player_dock(&mut a).expect("a joint holds the ship");
    assert!(
        dock[0] == my_id && dock[2] == station,
        "docked at the start station: {dock:?}"
    );
    run_line(&mut a, "undock @player");
    play(&mut a, 60);
    run_line(&mut a, &format!("dock {my_id} {station} {}", dock[3]));
    assert_eq!(player_dock(&mut a), Some(dock.clone()));
    play(&mut a, 60);
    assert_eq!(player_dock(&mut a), Some(dock.clone()), "the joint holds");
    let apart = |app: &App, me: Entity, start: Entity| {
        at(app, me).centre().distance(at(app, start).centre())
    };
    let (saved_apart, velocities) = (apart(&a, me, start), (at(&a, me), at(&a, start)));
    assert!(
        (velocities.0.velocity - velocities.1.velocity).length() < 0.05,
        "the docked hulls move as one: {velocities:?}"
    );

    pause(&mut a, true);
    let saved_at = leave_save(&mut a);
    copy_world(&worlds.join("continuity"), &loads.join("continuity"));
    drop(a);
    let mut b = boot();
    load_game(&mut b, &loads, "continuity");
    update_until(&mut b, "the loaded world playing", |app| {
        armed(app) && player(app).is_some() && play_seconds(app) > saved_at
    });
    play(&mut b, 120);
    assert_eq!(
        player_dock(&mut b),
        Some(dock),
        "the Load keeps the joint between the same ports"
    );
    let (me, start) = (player(&mut b).unwrap(), start_station(&mut b));
    let loaded_apart = apart(&b, me, start);
    assert!(
        (loaded_apart - saved_apart).abs() < 0.05,
        "the loaded joint holds the pair where the save had it: {loaded_apart} off {saved_apart}"
    );
    run_line(&mut b, "cheats enable");
    run_line(&mut b, "undock @player");
    assert_eq!(player_dock(&mut b), None);
    play(&mut b, 60);
    assert!(
        b.world().get::<DockedShip>(me).is_none(),
        "the released ship stays free"
    );
}

/// Frames shorter than a fixed tick dock the ship before its first physics
/// step, which is when avian still takes a body's pose from its `Transform`.
#[test]
fn a_new_game_docks_at_rest_when_frames_are_shorter_than_a_tick() {
    let dir = tempfile::tempdir().unwrap();
    set_env(dir.path());
    let mut a = boot();
    a.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_micros(
        3_100,
    )));
    new_game_as(&mut a, dir.path(), 17, "base/transport");
    let mut fastest = 0.0_f32;
    let mut docked_frames = 0;
    for _ in 0..20_000 {
        a.update();
        std::thread::sleep(Duration::from_micros(200));
        let Some(me) = player(&mut a) else { continue };
        if a.world().get::<DockedShip>(me).is_none() {
            continue;
        }
        docked_frames += 1;
        fastest = fastest.max(a.world().get::<LinearVelocity>(me).unwrap().length());
        if docked_frames == 200 {
            break;
        }
    }
    assert_eq!(docked_frames, 200, "the new game docks the player's ship");
    assert!(
        fastest < 0.1,
        "a docked ship stands still, it reached {fastest} u/s"
    );
}
