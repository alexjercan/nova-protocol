//! field_repair_sandbox: fly a hurt ship with its docking port and a shoulder
//! plate shot off, away from any station dock, and do what can be done there:
//! plate repair jobs on the hurt sections, and Remove on a lost section. The
//! lost port cannot be rebuilt here, and as the only port it cannot be removed.
//!
//! The player's hull is the tender from `shared/docking_pair.rs`: a bow port,
//! a reinforced bow plate, the bridge, two light shoulder plates and a drive.
//! It starts undocked in a void, 400 m off the shipped waystation's collar.
//! THE DAMAGE AND THE HOLD ARE DISCLOSED FIXTURE STATE:
//!
//! | What | Fixture |
//! | - | - |
//! | `bow`, `shoulder_starboard` | at 40 % of their max integrity |
//! | `dock_bow` (`DOCK-1`), `shoulder_port` (`HULL-2`) | lost: put to zero the way the damage path does |
//! | hold | 6 hull plates and the port's recipe: 1 frame, 2 mechanisms, 1 panel |
//! | interface | every feature, as in a generated world: a void hides Refit, and with it a lost section's Remove |
//!
//! What to do:
//!
//! 1. press Tab and open the Hull tab;
//! 2. click the dark `DOCK-1` block in the view: the Section panel shows its
//!    head and no Rebuild, although the hold carries the port's recipe, and a
//!    disabled Remove that hints "Last docking port";
//! 3. click the dark `HULL-2` block and press Remove: the plate leaves the
//!    design, for good and with nothing back;
//! 4. click a hurt hull plate, press Max, then Repair: In progress shows the
//!    job, its bar and its time left;
//! 5. close Tab. The job runs while you fly: the speed chip shows it as an
//!    icon in a ring. The open interface holds it.
//!
//! The diagnostics layer (F3) is on at start: the running jobs, the plates
//! and parts in the hold, whether the port is live and whether `HULL-2` is
//! still in the design.
//!
//! ```text
//! nix develop --command cargo run --example field_repair_sandbox --features debug
//! ```
//!
//! No deadline ends the run unless `NOVA_AUTOPILOT=1` is set. Then a smoke
//! walk checks the staging, opens the Hull pane, picks `DOCK-1` on its badge
//! in the view and checks that no Rebuild shows and that Remove is refused.
//! It picks `HULL-2`, clicks Remove and checks the design, the hull's health
//! pool and the hold. It then selects the bow plate, clicks Max and Repair,
//! closes the interface, waits for the job to end and checks the plate's
//! Health and the hold. `NOVA_CAPTURE=1` hides the diagnostics panel and the
//! status bar, then shoots the flight view, the pane with the lost port, the
//! pane after the removal, the pane with the job and the flight view after it.

#[expect(dead_code, reason = "this example flies the tender and moors no spar")]
#[path = "shared/docking_pair.rs"]
mod docking_pair;
#[path = "shared/open_world_stage.rs"]
mod open_world_stage;
#[path = "shared/station_void.rs"]
mod station_void;

use bevy::prelude::*;
use diagnostics::{DiagnosticsPanel, DiagnosticsSystems};
use nova_protocol::{nova_debug::diagnostics, prelude::*};

/// The waystation's park, meters: 400 m ahead of the tender's bow port.
const STATION_POSITION: Meters3 = Meters3::new(0.0, 0.0, -400.0);
/// The station's scenario id and name.
const STATION_ID: &str = "waystation";
const STATION_NAME: &str = "WAYSTATION";
/// The player's ship name.
const PLAYER_NAME: &str = "Tender";

/// The design id of the port the fixture loses.
const LOST_PORT: &str = "dock_bow";
/// The design id of the plate the fixture loses.
const LOST_PLATE: &str = "shoulder_port";
/// The design ids of the plates the fixture hurts.
const HURT_SECTIONS: [&str; 2] = ["bow", "shoulder_starboard"];
/// The share of max integrity a hurt section keeps.
const HURT_SHARE: f32 = 0.4;
/// Hull plates in the hold.
const PLATES: u32 = 6;
/// The docking port's recipe parts, in the hold, so that no Rebuild shows for
/// another cause than the missing dock.
const PORT_PARTS: [(&str, u32); 3] = [("base/Frame", 1), ("base/Mechanism", 2), ("base/Panel", 1)];

/// The intro line.
const INTRO: &str =
    "Hurt and portless: Tab, Hull, Remove lost HULL-2, Repair a plate, then close Tab and fly.";

const HULL_PLATE_HEALTH: f32 = 45.0;
const PLATE_REPAIR_SECS: f32 = 4.0;

fn main() -> bevy::app::AppExit {
    let mut app = AppBuilder::new()
        .with_game_plugins(field_repair_plugin)
        .build();
    // The script reads a world that stands still behind the TAB interface.
    app.insert_resource(InterfaceTimeType::Stops);
    station_void::stand_in_for_the_open_world(&mut app);
    app.add_plugins(diagnostics::DiagnosticsHintPlugin::new(INTRO));
    app.add_systems(
        PostUpdate,
        draw_the_repairs
            .in_set(DiagnosticsSystems)
            .after(TransformSystems::Propagate)
            .run_if(in_state(GameStates::Playing)),
    );

    if std::env::var_os("NOVA_AUTOPILOT").is_some() {
        app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
            bevy::ecs::error::panic,
        ));
        app.add_systems(Startup, force_capture_resolution);
    }
    app.add_plugins(smoke::script());

    app.run()
}

fn field_repair_plugin(app: &mut App) {
    app.init_resource::<Staging>();
    app.add_systems(OnEnter(GameAssetsStates::Loaded), load_the_void);
    app.add_systems(
        Update,
        stage_the_damage.run_if(in_state(GameStates::Playing)),
    );
}

fn load_the_void(mut commands: Commands, game_assets: Res<GameAssets>) {
    let mut stacks = vec![("base/HullPlate", PLATES)];
    stacks.extend(PORT_PARTS);
    let player = station_void::player(
        PLAYER_NAME,
        Meters3::ZERO,
        SpaceshipConfig {
            controller: SpaceshipController::Player(PlayerControllerConfig::default()),
            look: ShipLook::styled("base/industrial"),
            design: ShipDesignSource::Inline(docking_pair::tender()),
            inventory: station_void::stock(&stacks),
            ..default()
        },
    );
    commands.trigger(LoadScenario::strict(station_void::void(
        "field_repair_sandbox",
        "Field Repair Sandbox",
        vec![
            station_void::waystation(STATION_ID, STATION_NAME, STATION_POSITION),
            player,
        ],
        &[(Meters3::ZERO, 1.0), (STATION_POSITION, 1.0)],
        &game_assets,
    )));
}

/// Whether the fixture damage was put on the hull. The staging stops there,
/// so a repair is never undone. `repair` is the bow's Health and the plates
/// queued when the smoke walk saw its job start; `removal` is the hull's
/// health pool, the lost plate's health and the hold before the smoke walk
/// removed it.
#[derive(Resource, Default)]
struct Staging {
    damaged: bool,
    repair: Option<(f32, u32)>,
    removal: Option<(f32, f32, ShipInventory)>,
}

/// The live section of `player` with design id `id`.
fn section_of(world: &mut World, player: Entity, id: &str) -> Option<Entity> {
    let mut sections = world.query_filtered::<(Entity, &EntityId, &ChildOf), With<SectionMarker>>();
    sections
        .iter(world)
        .find(|(_, found, child)| found.0 == id && child.parent() == player)
        .map(|(entity, ..)| entity)
}

/// Hurt two plates and put the port and the third at zero, once, as soon as
/// the player's sections carry their health.
fn stage_the_damage(world: &mut World) {
    if world.resource::<Staging>().damaged {
        return;
    }
    let Some(player) = station_void::player_root(world) else {
        return;
    };
    let mut targets = Vec::new();
    for id in HURT_SECTIONS.into_iter().chain([LOST_PORT, LOST_PLATE]) {
        match section_of(world, player, id) {
            // Wait for the ship graph: it is built a frame after the
            // sections spawn and reads every section, so a port despawned
            // before then races the graph's own writes.
            Some(section)
                if world.get::<Health>(section).is_some()
                    && world.get::<ConnectedTo>(section).is_some() =>
            {
                targets.push((id, section));
            }
            _ => return,
        }
    }
    for (id, section) in targets {
        let mut health = world
            .get_mut::<Health>(section)
            .expect("field_repair_sandbox: a section carries its health");
        if id == LOST_PORT || id == LOST_PLATE {
            health.current = 0.0;
            world.entity_mut(section).insert(HealthZeroMarker);
        } else {
            health.current = health.max * HURT_SHARE;
        }
    }
    world.resource_mut::<Staging>().damaged = true;
    info!("field_repair_sandbox: hurt {HURT_SECTIONS:?} and lost {LOST_PORT} and {LOST_PLATE}; TAB opens the interface");
}

/// The panel: the running jobs, the hold's plates and port parts, whether the
/// port is live and whether the lost plate is still in the design.
fn draw_the_repairs(
    mut panel: ResMut<DiagnosticsPanel>,
    items: Res<GameItems>,
    pause: Option<Res<State<PauseStates>>>,
    q_player: Query<
        (
            &ShipInventory,
            &ShipDesignSections,
            Option<&ShipRepairJobs>,
            Option<&Children>,
        ),
        With<PlayerSpaceshipMarker>,
    >,
    q_ids: Query<&EntityId, With<SectionMarker>>,
) {
    let Ok((hold, design, jobs, children)) = q_player.single() else {
        return;
    };
    let jobs = jobs.map_or(&[][..], |jobs| jobs.0.as_slice());
    if jobs.is_empty() {
        panel.line("Jobs: none".to_string());
    }
    for job in jobs {
        let what = match job.work {
            RepairWorkType::Plates { queued, spent, .. } => format!("plates {spent}/{queued}"),
            RepairWorkType::Rebuild { .. } => "rebuild".to_string(),
        };
        panel.line(format!(
            "Job {}: {what}, {:.0} %, {:.0} s left",
            job.code,
            job.progress() * 100.0,
            job.remaining_secs().unwrap_or(0.0)
        ));
    }
    let plate = ItemDesignId::from("base/HullPlate");
    let parts: Vec<String> = PORT_PARTS
        .iter()
        .map(|(id, _)| {
            let id = ItemDesignId::from(*id);
            format!("{} {}", hold.count(&id), items.design(&id).name)
        })
        .collect();
    panel.line(format!(
        "Hold: {} hull plates, {}",
        hold.count(&plate),
        parts.join(", ")
    ));
    let port_live = children
        .into_iter()
        .flatten()
        .filter_map(|child| q_ids.get(*child).ok())
        .any(|id| id.0 == LOST_PORT);
    panel.line(format!(
        "DOCK-1: {}",
        if port_live { "live" } else { "lost" }
    ));
    panel.line(format!(
        "HULL-2: {}",
        if design.get(LOST_PLATE).is_some() {
            "lost, in the design"
        } else {
            "removed from the design"
        }
    ));
    panel.detail(format!(
        "Plate job: {:.0} HP per plate every {PLATE_REPAIR_SECS:.0} s",
        HULL_PLATE_HEALTH
    ));
    if station_void::interface_up(pause.as_deref()) {
        panel.hint("Ship", "Remove HULL-2, repair a plate, close Tab");
    } else {
        panel.hint("TAB", "Hull > Remove, Repair");
    }
}

mod smoke {
    use std::sync::Arc;

    use bevy::ui::InteractionDisabled;
    use nova_protocol::{
        nova_debug::harness::{
            capturing, press_action, release_action, AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS,
        },
        nova_interface::{hull::prelude::HullRuntime, pane::InterfacePaneType},
    };
    use nova_ui::prelude::{Tooltip, VerbGate};

    use super::*;

    /// Seconds the walk gives the void to load and the damage to land.
    const LOAD_SECS: f32 = 120.0;
    /// Seconds any later beat may stall before the walk fails it.
    const BEAT_SECS: f32 = 60.0;
    /// Seconds the plate job gets: its game time, slowed by a
    /// software-rendered GPU.
    const REPAIR_SECS: f32 = 240.0;
    /// Frames the Hull pane gets to build its schematic and its lists.
    const SETTLE_FRAMES: u32 = 10;

    /// The view badge of the lost port, and the Rebuild its pick must not
    /// show in the Section panel while undocked.
    const LOST_BADGE: &str = "HullLost-DOCK-1";
    const REBUILD_BUTTON: &str = "HullRebuild-DOCK-1";
    /// The view badge of the lost plate.
    const PLATE_BADGE: &str = "HullLost-HULL-2";
    /// The Section panel's Remove button.
    const REMOVE_BUTTON: &str = "HullDelete";

    /// The frames the capture path writes.
    const FLIGHT_SHOT: &str = "field-repair-sandbox-flight.png";
    const LOST_SHOT: &str = "field-repair-sandbox-lost.png";
    const REMOVED_SHOT: &str = "field-repair-sandbox-removed.png";
    const PANE_SHOT: &str = "field-repair-sandbox-pane.png";
    const REPAIRED_SHOT: &str = "field-repair-sandbox-repaired.png";

    /// The plate the walk repairs.
    const REPAIRED_SECTION: &str = HURT_SECTIONS[0];

    /// Hide the diagnostics panel and the status bar on the capture path:
    /// the sandbox's dress, not the game's.
    fn hide_the_dress(world: &mut World) {
        if let Some(mut overlays) =
            world.get_resource_mut::<nova_protocol::nova_debug::hud::overlays::DebugOverlays>()
        {
            overlays.diagnostics = false;
        }
        nova_protocol::nova_debug::harness::hide_status_bar(world);
    }

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    /// The design section `id` of the player is live.
    fn live(world: &World, id: &str) -> bool {
        let Some(player) = world
            .try_query_filtered::<Entity, With<PlayerSpaceshipMarker>>()
            .and_then(|mut query| query.iter(world).next())
        else {
            return false;
        };
        world
            .try_query_filtered::<(&EntityId, &ChildOf), With<SectionMarker>>()
            .is_some_and(|mut query| {
                query
                    .iter(world)
                    .any(|(found, child)| found.0 == id && child.parent() == player)
            })
    }

    fn jobs(world: &World) -> Vec<RepairJob> {
        world
            .try_query_filtered::<&ShipRepairJobs, With<PlayerSpaceshipMarker>>()
            .and_then(|mut query| query.iter(world).next().map(|jobs| jobs.0.clone()))
            .unwrap_or_default()
    }

    fn held(world: &mut World, id: &str) -> u32 {
        let player = station_void::player_root(world).expect("field_repair_sandbox: a player");
        world
            .get::<ShipInventory>(player)
            .expect("field_repair_sandbox: the player carries a hold")
            .count(&ItemDesignId::from(id))
    }

    /// The staging: undocked, the port and a plate lost, two plates hurt, the
    /// hold full.
    fn assert_the_staging(world: &mut World) {
        let player = station_void::player_root(world).expect("field_repair_sandbox: a player");
        assert!(
            world.get::<DockedShip>(player).is_none(),
            "field_repair_sandbox: the player starts undocked"
        );
        for id in [LOST_PORT, LOST_PLATE] {
            assert!(!live(world, id), "field_repair_sandbox: {id} is lost");
        }
        for id in HURT_SECTIONS {
            let section = section_of(world, player, id)
                .unwrap_or_else(|| panic!("field_repair_sandbox: {id} is live"));
            let health = world
                .get::<Health>(section)
                .expect("field_repair_sandbox: a section carries its health");
            assert!(
                health.current < health.max,
                "field_repair_sandbox: {id} is hurt: {health:?}"
            );
        }
        assert_eq!(held(world, "base/HullPlate"), PLATES);
        for (id, count) in PORT_PARTS {
            assert_eq!(held(world, id), count, "field_repair_sandbox: {id} aboard");
        }
        info!("field_repair_sandbox: PASS staged undocked, {LOST_PORT} and {LOST_PLATE} lost, two plates hurt");
    }

    /// Shown texts that read `wanted`, whatever their case.
    fn shown_texts(world: &World, wanted: &str) -> usize {
        world
            .try_query::<(&Text, &ComputedNode, &InheritedVisibility)>()
            .map_or(0, |mut texts| {
                texts
                    .iter(world)
                    .filter(|(text, node, visible)| {
                        visible.get() && node.size().x > 0.0 && text.0.eq_ignore_ascii_case(wanted)
                    })
                    .count()
            })
    }

    /// The lost port is picked and its head shows, with no Rebuild button or
    /// head and no Craft chain or Raw table, and nothing changed.
    fn assert_no_field_rebuild(world: &mut World) {
        assert_eq!(
            world.resource::<HullRuntime>().selected_lost(),
            Some(LOST_PORT),
            "field_repair_sandbox: the lost port is picked"
        );
        assert!(
            shown_texts(world, "● Destroyed") > 0,
            "field_repair_sandbox: the Section panel shows the lost head"
        );
        assert!(
            !world
                .query::<&Name>()
                .iter(world)
                .any(|name| name.as_str() == REBUILD_BUTTON),
            "field_repair_sandbox: no {REBUILD_BUTTON} while undocked"
        );
        for head in ["Rebuild", "Craft", "Raw"] {
            assert_eq!(
                shown_texts(world, head),
                0,
                "field_repair_sandbox: no {head} while undocked"
            );
        }
        assert!(jobs(world).is_empty(), "field_repair_sandbox: no job runs");
        assert!(!live(world, LOST_PORT));
        for (id, count) in PORT_PARTS {
            assert_eq!(held(world, id), count, "field_repair_sandbox: {id} aboard");
        }
        info!("field_repair_sandbox: PASS undocked, DOCK-1 offers no Rebuild");
    }

    fn named(world: &mut World, name: &str) -> Option<Entity> {
        world
            .query::<(Entity, &Name)>()
            .iter(world)
            .find_map(|(entity, found)| (found.as_str() == name).then_some(entity))
    }

    /// Remove's gate, whether it takes a press, and its tooltip words.
    fn remove_button(world: &mut World) -> (VerbGate, bool, String) {
        let button = named(world, REMOVE_BUTTON).expect("field_repair_sandbox: Remove");
        (
            world
                .get::<VerbGate>(button)
                .expect("field_repair_sandbox: Remove has a gate")
                .clone(),
            world.get::<InteractionDisabled>(button).is_none(),
            world
                .get::<Tooltip>(button)
                .expect("field_repair_sandbox: Remove has a tooltip")
                .0
                .clone(),
        )
    }

    /// The only port stays: Remove is disabled and hints why.
    fn assert_the_port_stays(world: &mut World) {
        assert_eq!(
            remove_button(world),
            (VerbGate::Disabled, false, "Last docking port".to_string()),
            "field_repair_sandbox: Remove keeps the only port"
        );
        info!("field_repair_sandbox: PASS DOCK-1 is the last docking port");
    }

    /// The player's hull health pool and hold.
    fn pool_and_hold(world: &mut World) -> (f32, ShipInventory) {
        let player = station_void::player_root(world).expect("field_repair_sandbox: a player");
        let pool = world
            .get::<Health>(player)
            .expect("field_repair_sandbox: the hull has a health pool")
            .max;
        let hold = world
            .get::<ShipInventory>(player)
            .expect("field_repair_sandbox: the player carries a hold")
            .clone();
        (pool, hold)
    }

    /// The design section of the lost plate, while the design has it.
    fn lost_plate(world: &mut World) -> Option<DesignSection> {
        let player = station_void::player_root(world).expect("field_repair_sandbox: a player");
        world
            .get::<ShipDesignSections>(player)
            .expect("field_repair_sandbox: the player keeps its design")
            .get(LOST_PLATE)
            .cloned()
    }

    /// Remove is ready on the lost plate; note what it must leave alone.
    fn ready_the_removal(world: &mut World) {
        assert_eq!(
            remove_button(world),
            (
                VerbGate::Ready,
                true,
                "Permanently remove this ghost section from the ship layout. No materials are \
                 recovered."
                    .to_string()
            ),
            "field_repair_sandbox: Remove takes the lost plate"
        );
        let health = lost_plate(world)
            .expect("field_repair_sandbox: the design has the lost plate")
            .config
            .base
            .health;
        let (pool, hold) = pool_and_hold(world);
        world.resource_mut::<Staging>().removal = Some((pool, health, hold));
    }

    /// The lost plate left the design: its health left the pool, nothing came
    /// back, and its badge and the pick are gone.
    fn assert_the_removal(world: &mut World) {
        assert!(
            lost_plate(world).is_none(),
            "field_repair_sandbox: {LOST_PLATE} left the design"
        );
        let (pool, health, hold) = world
            .resource::<Staging>()
            .removal
            .clone()
            .expect("field_repair_sandbox: the removal was readied");
        let (pool_now, hold_now) = pool_and_hold(world);
        assert_eq!(pool_now, pool - health, "field_repair_sandbox: the pool");
        assert_eq!(hold_now, hold, "field_repair_sandbox: nothing comes back");
        assert!(
            named(world, PLATE_BADGE).is_none(),
            "field_repair_sandbox: the badge is gone"
        );
        assert_eq!(world.resource::<HullRuntime>().selected_lost(), None);
        info!("field_repair_sandbox: PASS removed {LOST_PLATE}, pool {pool} -> {pool_now} HP");
    }

    fn repaired_section(world: &mut World) -> (Entity, Health) {
        let player = station_void::player_root(world).expect("field_repair_sandbox: a player");
        let section = section_of(world, player, REPAIRED_SECTION)
            .expect("field_repair_sandbox: the repaired plate is live");
        let health = world
            .get::<Health>(section)
            .expect("field_repair_sandbox: a section carries its health")
            .clone();
        (section, health)
    }

    /// Step the selection with `viewer_next` until it is the repaired plate.
    fn select_the_plate(world: &mut World, frame: u32) {
        let (section, _) = repaired_section(world);
        if frame.is_multiple_of(2) && world.resource::<HullRuntime>().selected() != Some(section) {
            press_action("viewer_next")(world);
        } else {
            release_action("viewer_next")(world);
        }
    }

    fn the_plate_is_selected(world: &World) -> bool {
        let selected = world
            .get_resource::<HullRuntime>()
            .and_then(HullRuntime::selected);
        selected.is_some_and(|selected| {
            world
                .get::<EntityId>(selected)
                .is_some_and(|id| id.0 == REPAIRED_SECTION)
        })
    }

    /// The pane started one plate job on the plate and took nothing yet.
    fn assert_the_job(world: &mut World) {
        let (section, health) = repaired_section(world);
        let needed = ((health.max - health.current) / HULL_PLATE_HEALTH).ceil() as u32;
        let jobs = jobs(world);
        let [RepairJob {
            work:
                RepairWorkType::Plates {
                    entity: target,
                    queued,
                    spent: 0,
                    ..
                },
            ..
        }] = jobs.as_slice()
        else {
            panic!("field_repair_sandbox: one fresh plate job runs: {jobs:?}");
        };
        assert_eq!(*target, section);
        assert_eq!(*queued, needed.min(PLATES), "field_repair_sandbox: Max");
        assert_eq!(held(world, "base/HullPlate"), PLATES);
        let queued = *queued;
        world.resource_mut::<Staging>().repair = Some((health.current, queued));
        info!("field_repair_sandbox: PASS the pane started a plate job of {queued} plates");
    }

    /// The plate gained its Health, only its plates left the hold, and the
    /// port is still lost.
    fn assert_the_repair(world: &mut World) {
        let (from, queued) = world
            .resource::<Staging>()
            .repair
            .expect("field_repair_sandbox: the job was checked");
        let (_, health) = repaired_section(world);
        assert_eq!(
            health.current,
            (from + queued as f32 * HULL_PLATE_HEALTH).min(health.max),
            "field_repair_sandbox: the plate was repaired from {from}"
        );
        assert_eq!(held(world, "base/HullPlate"), PLATES - queued);
        for (id, count) in PORT_PARTS {
            assert_eq!(held(world, id), count, "field_repair_sandbox: {id} aboard");
        }
        assert!(
            jobs(world).is_empty(),
            "field_repair_sandbox: the job ended"
        );
        assert!(!live(world, LOST_PORT), "field_repair_sandbox: port lost");
        info!(
            "field_repair_sandbox: PASS undocked plate repair {from} -> {} HP",
            health.current
        );
    }

    /// The smoke walk. Inert unless `NOVA_AUTOPILOT` is set.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        AutopilotPlugin::<GameStates>::new()
            .step("field repair sandbox: load the void and stage the damage")
            .enter(GameStates::Loading)
            .until(when(|world| {
                world
                    .get_resource::<Staging>()
                    .is_some_and(|staging| staging.damaged)
                    && !live(world, LOST_PORT)
                    && !live(world, LOST_PLATE)
            }))
            .deadline(LOAD_SECS)
            .add()
            .step("field repair sandbox: check the staging")
            .on_enter(|world: &mut World| {
                assert_the_staging(world);
                if capturing() {
                    hide_the_dress(world);
                }
            })
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("field repair sandbox: shoot the flight view")
            .on_enter(|world: &mut World| shoot(world, FLIGHT_SHOT))
            .until(shot_written(FLIGHT_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step("field repair sandbox: open the Hull pane")
            .on_enter(|world: &mut World| {
                station_void::open_pane(world, InterfacePaneType::Hull);
            })
            .until(ui_node_present(LOST_BADGE))
            .deadline(BEAT_SECS)
            .add()
            .step("field repair sandbox: settle the pane")
            .until(frames(SETTLE_FRAMES))
            .add()
            .click_named(
                "field repair sandbox: pick the lost DOCK-1",
                LOST_BADGE,
                when(|world| {
                    world
                        .get_resource::<HullRuntime>()
                        .is_some_and(|runtime| runtime.selected_lost() == Some(LOST_PORT))
                }),
                BEAT_SECS,
            )
            .step("field repair sandbox: settle the lost pick")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("field repair sandbox: check that no Rebuild shows")
            .on_enter(assert_no_field_rebuild)
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("field repair sandbox: check that Remove keeps DOCK-1")
            .on_enter(assert_the_port_stays)
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("field repair sandbox: shoot the lost port")
            .on_enter(|world: &mut World| shoot(world, LOST_SHOT))
            .until(shot_written(LOST_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .click_named(
                "field repair sandbox: pick the lost HULL-2",
                PLATE_BADGE,
                when(|world| {
                    world
                        .get_resource::<HullRuntime>()
                        .is_some_and(|runtime| runtime.selected_lost() == Some(LOST_PLATE))
                }),
                BEAT_SECS,
            )
            .step("field repair sandbox: settle the lost plate")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("field repair sandbox: check that Remove is ready")
            .on_enter(ready_the_removal)
            .until(frames(SETTLE_FRAMES))
            .add()
            .click_named(
                "field repair sandbox: remove the lost plate",
                REMOVE_BUTTON,
                when(|world| {
                    world
                        .get_resource::<HullRuntime>()
                        .is_some_and(|runtime| runtime.selected_lost().is_none())
                }),
                BEAT_SECS,
            )
            .step("field repair sandbox: settle the removal")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("field repair sandbox: check the removal")
            .on_enter(assert_the_removal)
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("field repair sandbox: shoot the removal")
            .on_enter(|world: &mut World| shoot(world, REMOVED_SHOT))
            .until(shot_written(REMOVED_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step("field repair sandbox: select the bow plate")
            .each(|world, _, frame| select_the_plate(world, frame))
            .until(when(the_plate_is_selected))
            .deadline(BEAT_SECS)
            .add()
            .step("field repair sandbox: let the select key up")
            .on_enter(release_action("viewer_next"))
            .until(frames(SETTLE_FRAMES))
            .add()
            .click_named(
                "field repair sandbox: draft Max",
                "HullRepairMax",
                frames(SETTLE_FRAMES),
                BEAT_SECS,
            )
            .click_named(
                "field repair sandbox: repair the plate",
                "HullRepair",
                when(|world| !jobs(world).is_empty()),
                BEAT_SECS,
            )
            .step("field repair sandbox: check the job")
            .on_enter(assert_the_job)
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("field repair sandbox: shoot the pane")
            .on_enter(|world: &mut World| shoot(world, PANE_SHOT))
            .until(shot_written(PANE_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step("field repair sandbox: close the interface")
            .on_enter(|world: &mut World| {
                world
                    .resource_mut::<NextState<PauseStates>>()
                    .set(PauseStates::Unpaused);
            })
            .until(when(|world| jobs(world).is_empty()))
            .deadline(REPAIR_SECS)
            .add()
            .step("field repair sandbox: check the repair")
            .on_enter(assert_the_repair)
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("field repair sandbox: shoot the repaired plate")
            .on_enter(|world: &mut World| shoot(world, REPAIRED_SHOT))
            .until(shot_written(REPAIRED_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
    }
}
