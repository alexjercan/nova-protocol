//! start_role_sandbox: start the open world as any start role, and fly it.
//!
//! Boots the shipped app and starts New Game on a pinned seed as the picked
//! start role, as the Create World modal does after the role page, but
//! without a save folder: nothing this run does is saved. The role comes from
//! `NOVA_SANDBOX_ROLE=<start role id>`, as in `job_board_sandbox` and
//! `encounter_sandbox`, else `industrial`; an id no loaded mod authors stops
//! the run and names the known ones. The base roles are `industrial`,
//! `scavenger`, `transport`, `bounty_hunter`, `military` and `pirate`.
//!
//! `--start-km <km>` (or `NOVA_START_KM`) jumps the player that far out
//! along +X once the spawn's window is in, to fly where the advancement curve
//! fields larger hulls: small hulls only in the inner rings, medium ones near
//! 2,000 km, the largest past 3,000 km. Each generated hull is labelled with
//! its span.
//!
//! What to try:
//!
//! 1. fly the role's hull with its bound kit: the trigger fires every
//!    turret, `R` the railgun, `F` the torpedo bay, `V` the mining beam;
//! 2. TAB opens the interface: the Hull tab shows the hull, `M` steps to the
//!    Map, and `C` there draws the chart of the cells entered;
//! 3. `;` opens the shell: `cheats enable`, then `credits give <ship-id>
//!    1000` or `credits set <ship-id> 0`, with the ship id from the detail
//!    list (`Shift+F3`);
//! 4. Esc opens the pause menu; Settings > Graphics has Pause when
//!    unfocused;
//! 5. jettison and take back: the start docks you at your starting station,
//!    and a docked ship cannot jettison, so press `D` (Dock) to let go. Then
//!    TAB, Inventory, click a hold row, Jettison, pick the quantity, Confirm;
//!    the canister leaves the intake door. Then
//!    fly the intake door (top or bottom face, per its label) onto the
//!    canister: the box in front of the door is the pickup area.
//!
//! ```text
//! env NOVA_SANDBOX_ROLE=pirate nix develop --command cargo run --example start_role_sandbox --features debug
//! ```
//!
//! The diagnostics panel (`F3`) shows the role, the hull, the live balance
//! and hold. The gizmos ring each generated hull at its containment radius,
//! labelled with its span; draw each ship's intake face, its pickup area
//! (the trigger box), its pull range and its normal, with the player's intake labelled by its face and READY while a
//! pickup is armed; and ring
//! each drifting canister, labelled with its contents. `TAB` is hinted while
//! nothing drifts and `W` while a canister does. Detail (`Shift+F3`) adds the
//! kit, the hull's value at ask and its sections live, the cell and the
//! distance from the origin, the generated hulls in the window, and the last
//! jettison and pickup (item, count).
//!
//! Under `NOVA_AUTOPILOT=1` a smoke walk waits for the window,
//! checks the player is the role's hull with the role's kit and an intake,
//! waits for the start to dock it at its starting station, lets go of the
//! dock, jettisons one unit of the kit's last item as the Inventory pane's
//! Jettison applies its plan, waits for the panel to log it, and shoots
//! `start-role-<role>.png` with `NOVA_CAPTURE=1`. The `military` walk, while
//! still docked, also prices a kinetic PDC against the station's stock as the
//! Catalogue does, adds one at a free socket through the Hull pane's add
//! command, and checks that the kit's frame and a panel left the hold and
//! the 348 cr and the two mechanisms moved from the start station: the
//! station stocks one recipe of every part it builds, and the poorest start
//! can buy one. The military role has no research grant, so the walk first
//! GIVES THE PLAYER `base/pdc_ammo`, closed under its needs (a disclosed
//! fixture). It then proves its fitted Serpent bay is a first-fit perk
//! only: it logs the start station's advancement, tier, research and builds,
//! checks the hull carries the bay and neither the station nor the player
//! holds `base/torpedo_bays`, and PUTS ONE BAY RECIPE OF PARTS IN THE HOLD (a
//! disclosed fixture, so the payment never refuses). The Place gate
//! (`plan_section_add`) on the live station refuses the bay as
//! `NotResearched`, and the Hull pane's add command at every free socket adds
//! no bay and moves no part or credit. THE STATION THEN HOLDS
//! `base/torpedo_bays` (a disclosed fixture, its builds requeued by
//! `queue_station_builds`): the gate still refuses the bay, because a station
//! gives no blueprint. THE PLAYER THEN HOLDS `base/torpedo_bays`, closed
//! under its needs (a disclosed fixture). At a start station below T2 the
//! gate and the command first refuse the bay as `AboveTier`, and THE STATION
//! IS THEN RAISED TO T2 (a disclosed fixture). The gate allows the bay, and
//! the same command at a socket it refused adds one, paid from the hold.
//! Unset, no walk and no deadline run.

#[path = "shared/open_world_stage.rs"]
mod open_world_stage;

use avian3d::prelude::Position;
use bevy::prelude::*;
use clap::Parser;
use diagnostics::{palette, DiagnosticsGizmos, DiagnosticsPanel, DiagnosticsSystems};
use nova_protocol::{nova_debug::diagnostics, prelude::*};
use open_world_stage::{body_by_id, cell_of, the_player, window_settled, OpenWorldStartPlugin};

#[derive(Parser)]
#[command(name = "start_role_sandbox")]
#[command(version = "1.0.0")]
#[command(
    about = "Start the open world as a picked start role, with no save folder, and fly it",
    long_about = None
)]
struct Cli {
    /// The world seed.
    #[arg(long, default_value_t = SANDBOX_SEED)]
    seed: u32,
    /// Jump this many kilometres out along +X once the spawn's window is in;
    /// else `NOVA_START_KM`, else stay at the spawn.
    #[arg(long)]
    start_km: Option<f32>,
}

/// The default world seed: the one the station sandboxes and
/// `system_start_roles` use.
const SANDBOX_SEED: u32 = 10;
/// The start role the player spawns as when `NOVA_SANDBOX_ROLE` is unset.
const SANDBOX_ROLE: &str = "industrial";

/// The start role this run plays: `NOVA_SANDBOX_ROLE`, else [`SANDBOX_ROLE`].
fn sandbox_role() -> String {
    std::env::var("NOVA_SANDBOX_ROLE").unwrap_or_else(|_| SANDBOX_ROLE.to_string())
}

fn main() -> bevy::app::AppExit {
    let cli = Cli::parse();
    let role = sandbox_role();
    let start_km = cli.start_km.or_else(|| {
        std::env::var("NOVA_START_KM").ok().map(|km| {
            km.parse()
                .unwrap_or_else(|_| panic!("start role sandbox: NOVA_START_KM '{km}' is no number"))
        })
    });
    open_world_stage::isolate_the_profile(env!("CARGO_CRATE_NAME"));
    let shot = format!("start-role-{role}.png");

    let mut app = nova_protocol::prelude::editor_app(true, None);
    app.add_plugins(OpenWorldStartPlugin {
        seed: cli.seed,
        role: role.clone(),
    });
    app.insert_resource(Sandbox {
        role: role.clone(),
        start_km,
        phase: SandboxPhaseType::Streaming,
    });
    app.add_plugins(diagnostics::DiagnosticsHintPlugin::new(
        "fly the role's hull; jettison from the hold and scoop it back with the intake",
    ));
    app.add_systems(
        Update,
        drive_the_sandbox.run_if(in_state(GameStates::Playing)),
    );
    app.add_systems(
        PostUpdate,
        draw_the_start
            .in_set(DiagnosticsSystems)
            .after(TransformSystems::Propagate)
            .run_if(in_state(GameStates::Playing)),
    );
    app.init_resource::<IntakeLog>();
    app.add_observer(note_a_canister_born);
    app.add_observer(note_a_canister_gone);
    app.add_observer(note_a_jettison);
    app.add_observer(note_a_pickup);
    app.add_systems(
        PostUpdate,
        draw_the_intakes
            .in_set(DiagnosticsSystems)
            .after(draw_the_start)
            .after(TransformSystems::Propagate)
            .run_if(in_state(GameStates::Playing)),
    );

    if std::env::var_os("NOVA_AUTOPILOT").is_some() {
        app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
            bevy::ecs::error::panic,
        ));
        app.add_systems(Update, open_world_stage::hold_the_walk_clock);
        app.add_systems(
            Startup,
            nova_protocol::nova_debug::harness::force_capture_resolution,
        );
        app.init_resource::<smoke::RefitLog>();
        app.init_resource::<smoke::BayLog>();
        app.add_observer(smoke::note_an_add);
    }
    app.add_plugins(smoke::script(&shot, &role));

    app.run()
}

/// Where the sandbox's setup stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SandboxPhaseType {
    /// The window around the spawn is streaming in.
    Streaming,
    /// The player jumped out; the new window is streaming in.
    Jumped,
    /// The player has the run.
    Ready,
}

/// The sandbox's setup.
#[derive(Resource, Debug)]
struct Sandbox {
    role: String,
    start_km: Option<f32>,
    phase: SandboxPhaseType,
}

/// Jump the player out once the spawn's window is in, if asked, and hand it
/// the run once its window is in.
fn drive_the_sandbox(world: &mut World) {
    let phase = world.resource::<Sandbox>().phase;
    match phase {
        SandboxPhaseType::Streaming => {
            if !window_settled(world) {
                return;
            }
            let Some(km) = world.resource::<Sandbox>().start_km else {
                world.resource_mut::<Sandbox>().phase = SandboxPhaseType::Ready;
                info!("start role sandbox: ready at the spawn");
                return;
            };
            let Some(player) = the_player(world) else {
                return;
            };
            let at = Meters3(Vec3::X * km * 1_000.0);
            open_world_stage::jump_to(world, player, at);
            world.resource_mut::<Sandbox>().phase = SandboxPhaseType::Jumped;
            info!("start role sandbox: jumped {km} km out along +X");
        }
        SandboxPhaseType::Jumped => {
            if window_settled(world) {
                world.resource_mut::<Sandbox>().phase = SandboxPhaseType::Ready;
                info!("start role sandbox: ready");
            }
        }
        SandboxPhaseType::Ready => {}
    }
}

/// The role, the hull, the kit, the balance, the hold and the hull's value,
/// where the player stands, and every generated hull in the window ringed
/// and labelled with its span.
#[expect(
    clippy::too_many_arguments,
    reason = "one panel reading the role, the player, its sections and the world's hulls"
)]
fn draw_the_start(
    mut gizmos: Gizmos<DiagnosticsGizmos>,
    mut panel: ResMut<DiagnosticsPanel>,
    sandbox: Res<Sandbox>,
    roles: Res<GameStartRoles>,
    items: Option<Res<GameItems>>,
    q_player: Query<
        (
            &Position,
            &EntityId,
            &ShipDesignSections,
            &ShipCredits,
            &ShipInventory,
            &Children,
        ),
        With<PlayerSpaceshipMarker>,
    >,
    q_sections: Query<(&EntityId, &Health), With<SectionMarker>>,
    q_hulls: Query<
        (&GlobalTransform, &HullRadius, Has<StationMarker>),
        (With<GeneratedBodyId>, With<SpaceshipRootMarker>),
    >,
    config: Option<Res<nova_world::prelude::WorldConfig<NovaLayeredWorld>>>,
) {
    let role = roles.get_role(&StartRoleDesignId::from(sandbox.role.as_str()));
    match role {
        Some(role) => {
            panel.line(format!("{} ({})   hull {}", role.name, role.id, role.hull));
            let kit: Vec<String> = role
                .kit
                .stock
                .stacks()
                .map(|(item, count)| format!("{count} {item}"))
                .collect();
            panel.detail(format!("kit: {} cr, {}", role.kit.credits, kit.join(", ")));
        }
        None => panel.line(format!("role: '{}' is not loaded", sandbox.role)),
    }
    if sandbox.phase != SandboxPhaseType::Ready {
        panel.line(format!("setup: {:?}", sandbox.phase));
    }
    if let (Ok((position, id, design, credits, hold, children)), Some(items)) =
        (q_player.single(), items.as_deref())
    {
        let live: Vec<(String, f32)> = children
            .iter()
            .filter_map(|child| q_sections.get(child).ok())
            .map(|(id, health)| (id.0.clone(), health.current / health.max))
            .collect();
        let price = hull_price_cr(
            items,
            design.0.iter().map(|section| &section.config.base.build),
        );
        panel.line(format!(
            "{} cr   hold {:.0}/{:.0} kg",
            credits.0,
            hold.used_g(items) as f32 / 1_000.0,
            (u64::from(hold.used_g(items)) + u64::from(hold.free_g(items))) as f32 / 1_000.0,
        ));
        panel.detail(format!("ship id: {}", id.0));
        panel.detail(format!(
            "hull value: {price} cr at ask, {}/{} sections live",
            live.len(),
            design.0.len()
        ));
        let at = Meters3::from_engine(position.0);
        let cell = config
            .as_deref()
            .map(|config| SectorCoord::containing(at, config.sector_edge).to_string());
        panel.detail(format!(
            "cell {}   {:.1} km from the origin",
            cell.unwrap_or_else(|| "-".to_string()),
            at.distance(Meters3::ZERO).get() / 1_000.0
        ));
    }
    let mut spans: Vec<f32> = Vec::new();
    let mut stations = 0;
    for (transform, radius, station) in &q_hulls {
        let span = Meters::from_engine(radius.0 * 2.0).get();
        let centre = transform.translation();
        if station {
            stations += 1;
            diagnostics::sphere(&mut gizmos, centre, radius.0, palette::ZONE);
            panel.label(centre, format!("station {span:.0} m"));
        } else {
            spans.push(span);
            diagnostics::sphere(&mut gizmos, centre, radius.0, palette::TARGET);
            panel.label(centre, format!("{span:.0} m"));
        }
    }
    spans.sort_by(|a, b| b.total_cmp(a));
    panel.detail(format!(
        "generated hulls in the window: {} ships, {stations} stations; longest spans {:?} m",
        spans.len(),
        spans
            .iter()
            .take(5)
            .map(|span| span.round())
            .collect::<Vec<_>>()
    ));
}

/// One canister's contents as `(item, count)` pairs.
type Contents = Vec<(String, u32)>;

/// The player's last jettison and pickup. The intake triggers its event
/// after it spawns or despawns the canister, and the event names only the
/// intake, so the canister's contents wait in `moved` until the event says
/// which intake moved it.
#[derive(Resource, Default, Debug)]
struct IntakeLog {
    moved: Contents,
    last_jettison: Option<Contents>,
    last_pickup: Option<Contents>,
}

fn contents_of(canister: &CargoCanister) -> Contents {
    canister
        .stacks()
        .map(|(item, count)| (item.to_string(), count))
        .collect()
}

fn show_contents(contents: Option<&Contents>) -> String {
    contents.map_or_else(
        || "-".to_string(),
        |contents| {
            contents
                .iter()
                .map(|(item, count)| format!("{count} {item}"))
                .collect::<Vec<_>>()
                .join(", ")
        },
    )
}

fn note_a_canister_born(
    add: On<Add<CargoCanister>>,
    q_canisters: Query<&CargoCanister>,
    mut log: ResMut<IntakeLog>,
) {
    if let Ok(canister) = q_canisters.get(add.entity) {
        log.moved = contents_of(canister);
    }
}

fn note_a_canister_gone(
    remove: On<Remove<CargoCanister>>,
    q_canisters: Query<&CargoCanister>,
    mut log: ResMut<IntakeLog>,
) {
    if let Ok(canister) = q_canisters.get(remove.entity) {
        log.moved = contents_of(canister);
    }
}

/// True when `intake` is a section of the player ship.
fn on_the_player(
    intake: Entity,
    q_parents: &Query<&ChildOf>,
    q_player: &Query<(), With<PlayerSpaceshipMarker>>,
) -> bool {
    q_parents
        .get(intake)
        .is_ok_and(|parent| q_player.contains(parent.parent()))
}

fn note_a_jettison(
    ejected: On<CargoCanisterEjected>,
    q_parents: Query<&ChildOf>,
    q_player: Query<(), With<PlayerSpaceshipMarker>>,
    mut log: ResMut<IntakeLog>,
) {
    if on_the_player(ejected.entity, &q_parents, &q_player) {
        log.last_jettison = Some(std::mem::take(&mut log.moved));
    }
}

fn note_a_pickup(
    taken: On<CargoCanisterTaken>,
    q_parents: Query<&ChildOf>,
    q_player: Query<(), With<PlayerSpaceshipMarker>>,
    mut log: ResMut<IntakeLog>,
) {
    if on_the_player(taken.entity, &q_parents, &q_player) {
        log.last_pickup = Some(std::mem::take(&mut log.moved));
    }
}

/// Each live intake's face, pickup area, pull range and normal, each
/// drifting canister with its contents, and the player's intake traffic.
fn draw_the_intakes(
    mut gizmos: Gizmos<DiagnosticsGizmos>,
    mut panel: ResMut<DiagnosticsPanel>,
    log: Res<IntakeLog>,
    readiness: Option<Res<CargoPickupReadiness>>,
    q_player: Query<(Entity, &GlobalTransform), With<PlayerSpaceshipMarker>>,
    q_intakes: Query<
        (
            Entity,
            &GlobalTransform,
            &CargoIntakeSectionConfigHelper,
            &SectionCollider,
            &ChildOf,
        ),
        (With<CargoIntakeSectionMarker>, With<SectionMarker>),
    >,
    q_canisters: Query<(&GlobalTransform, &CargoCanister)>,
) {
    let player = q_player.single().ok();
    let ready = |intake: Entity| {
        readiness.as_deref().is_some_and(|readiness| {
            readiness
                .pairs
                .iter()
                .any(|pair| pair.intake == intake && pair.ready)
        })
    };
    let mut faces: Vec<&str> = Vec::new();
    for (intake, transform, config, collider, parent) in &q_intakes {
        let rotation = transform.rotation();
        let (face, normal) = cargo_intake_face(transform.translation(), rotation, *collider);
        let gap = config.capture_gap.to_engine();
        let mine = player.is_some_and(|(ship, _)| ship == parent.parent());
        let color = if ready(intake) {
            palette::PUSH
        } else if mine {
            palette::OK
        } else {
            palette::MUTED
        };
        gizmos.cube(
            Transform::from_translation(face + normal * gap * 0.5)
                .with_rotation(rotation)
                .with_scale(Vec3::new(
                    config.aperture_width.to_engine(),
                    config.aperture_height.to_engine(),
                    gap,
                )),
            color,
        );
        let range = config.pull_range.to_engine();
        diagnostics::ring(&mut gizmos, face, normal, range, color);
        diagnostics::vector(&mut gizmos, face, normal, range, color);
        if let Some((_, ship)) = player.filter(|_| mine) {
            let up = ship.rotation().inverse() * normal;
            let side = if up.y > 0.5 {
                "top"
            } else if up.y < -0.5 {
                "bottom"
            } else {
                "side"
            };
            faces.push(side);
            if ready(intake) {
                panel.label_tinted(
                    face + normal * range,
                    format!("intake ({side}) READY"),
                    palette::PUSH,
                );
            } else {
                panel.label_tinted(face + normal * range, format!("intake ({side})"), color);
            }
        }
    }
    let size = CARGO_CANISTER_SIZE.length() * 0.5;
    let mut drifting = 0;
    for (transform, canister) in &q_canisters {
        drifting += 1;
        let centre = transform.translation();
        diagnostics::sphere(&mut gizmos, centre, size, palette::TARGET);
        panel.label(centre, show_contents(Some(&contents_of(canister))));
    }
    let ready_now = player.map_or(0, |(ship, _)| {
        readiness.as_deref().map_or(0, |readiness| {
            readiness
                .pairs
                .iter()
                .filter(|pair| pair.ship == ship && pair.ready)
                .count()
        })
    });
    let intake = if faces.is_empty() {
        "no".to_string()
    } else {
        format!("yes ({})", faces.join(", "))
    };
    if drifting > 0 {
        if !faces.is_empty() {
            panel.hint("W", "fly the intake box onto the canister");
        }
    } else {
        panel.hint("TAB", "Inventory > Jettison");
    }
    panel.detail(format!(
        "intake: {intake}   canisters drifting: {drifting}   pickups ready: {ready_now}"
    ));
    panel.detail(format!(
        "last jettison: {}   last pickup: {}",
        show_contents(log.last_jettison.as_ref()),
        show_contents(log.last_pickup.as_ref())
    ));
}

mod smoke {
    use std::{
        collections::{BTreeMap, BTreeSet},
        sync::Arc,
    };

    use nova_protocol::{
        nova_debug::harness::{shoot, AutopilotPlugin},
        nova_events::engine::GameEvent,
        nova_interface::hull::SectionAddCommand,
    };

    use super::*;

    /// Seconds the world gets to start, stream and dock the player on a
    /// software GPU.
    const SETUP_SECS: f32 = 600.0;
    /// Seconds a shot gets to land.
    const SHOT_SECS: f32 = 120.0;
    /// Frames the scene gets to settle before the shot.
    const SETTLE_FRAMES: u32 = 10;
    /// Seconds the intake gets to open its door and drop the canister.
    const JETTISON_SECS: f32 = 120.0;
    /// Seconds the player gets to let go of its starting station.
    const UNDOCK_SECS: f32 = 120.0;
    /// The role whose walk buys a kinetic PDC at the start: its 1000 cr are
    /// the least of the six roles.
    const REFIT_ROLE: &str = "military";
    /// The kinetic PDC's add price at the start: 100 cr of work and two
    /// 124 cr mechanisms bought from the station at ask; the frame and the
    /// panel come from the start kit.
    const KINETIC_PDC_PRICE_CR: u32 = 348;
    /// The parts the add takes from the hold: every start kit carries a
    /// frame and two panels.
    const KINETIC_PDC_FROM_HOLD: [(&str, u32); 2] = [("Frame", 1), ("Panel", 1)];
    /// The parts the add buys from the station: what the kit lacks.
    const KINETIC_PDC_BOUGHT: [(&str, u32); 1] = [("Mechanism", 2)];
    /// Seconds the add gets to report.
    const ADD_SECS: f32 = 120.0;
    /// The node that opens the Serpent and Lance bays.
    const TORPEDO_BAYS_NODE: &str = "base/torpedo_bays";
    /// Seconds the refused bay asks get, one socket each `ADD_FRAMES`.
    const BAY_REFUSAL_SECS: f32 = 300.0;
    /// Frames an asked add gets to put its section in the design before the
    /// walk reads it as refused and asks at the next socket: the Hull pane
    /// applies one add command a frame.
    const ADD_FRAMES: u32 = 5;

    fn ready(world: &World) -> bool {
        world
            .get_resource::<Sandbox>()
            .is_some_and(|sandbox| sandbox.phase == SandboxPhaseType::Ready)
    }

    /// The player is the role's hull with the role's kit.
    fn assert_the_start(world: &mut World) {
        let id = world.resource::<Sandbox>().role.clone();
        let role = world
            .resource::<GameStartRoles>()
            .get_role(&StartRoleDesignId::from(id.as_str()))
            .cloned()
            .unwrap_or_else(|| panic!("start role sandbox: no role '{id}'"));
        let hull: Vec<String> = world
            .resource::<GameShipDesigns>()
            .get_design(&role.hull)
            .unwrap_or_else(|| panic!("start role sandbox: '{id}' names a missing hull"))
            .design
            .sections
            .iter()
            .map(|section| section.id.clone())
            .collect();
        let player = the_player(world).expect("start role sandbox: one player ship");
        let spawned: Vec<String> = world
            .get::<ShipDesignSections>(player)
            .expect("start role sandbox: the player carries its design")
            .0
            .iter()
            .map(|section| section.id.clone())
            .collect();
        assert_eq!(spawned, hull, "start role sandbox: '{id}' hull sections");
        let credits = world
            .get::<ShipCredits>(player)
            .expect("start role sandbox: the player carries a balance")
            .0;
        assert_eq!(credits, role.kit.credits, "start role sandbox: kit credits");
        let held: BTreeMap<String, u32> = world
            .get::<ShipInventory>(player)
            .expect("start role sandbox: the player carries a hold")
            .stacks()
            .map(|(item, count)| (item.to_string(), count))
            .collect();
        let kit: BTreeMap<String, u32> = role
            .kit
            .stock
            .stacks()
            .map(|(item, count)| (item.to_string(), count))
            .collect();
        assert_eq!(held, kit, "start role sandbox: kit stock");
        let mut q_intakes = world.query_filtered::<&ChildOf, With<CargoIntakeSectionMarker>>();
        assert!(
            q_intakes
                .iter(world)
                .any(|parent| parent.parent() == player),
            "start role sandbox: '{id}' hull has no intake"
        );
        let cell = world
            .get::<Position>(player)
            .and_then(|position| cell_of(world, position.0));
        info!(
            "start role sandbox: PASS '{id}' started as '{}' with {credits} cr and {held:?} in \
             cell {cell:?}",
            role.hull
        );
    }

    /// What the refit beat recorded: both balances, the station's stock of
    /// the bought parts and the hold's count of the kit parts before the
    /// add, the kinetic PDCs the design had, the
    /// free sockets the kinetic PDC fits at as (section id, socket id) with
    /// how many were asked and the step frame of the last ask, and the
    /// `OnAdded` event payload the add fired.
    #[derive(Resource, Default, Debug)]
    pub(super) struct RefitLog {
        player_cr: u32,
        station_cr: u32,
        stocked: BTreeMap<ItemDesignId, u32>,
        held: BTreeMap<ItemDesignId, u32>,
        pdcs: usize,
        sockets: Vec<(String, String)>,
        asked: usize,
        asked_at: u32,
        added: Option<serde_json::Value>,
    }

    /// What the torpedo gate beat recorded: the bays the design had, the
    /// player's balance and the hold's count of the bay's parts after the
    /// fixture, the free sockets the bay fits at, how many were asked, the
    /// step frame of the last ask, whether every ask was refused, and the
    /// `OnAdded` event payload of the bay add.
    #[derive(Resource, Default, Debug)]
    pub(super) struct BayLog {
        bays: usize,
        player_cr: u32,
        held: BTreeMap<ItemDesignId, u32>,
        sockets: Vec<(String, String)>,
        asked: usize,
        asked_at: u32,
        refused: bool,
        added: Option<serde_json::Value>,
    }

    /// Record the `OnAdded` event an add fires, as a run recorder would: the
    /// kinetic PDC's in the refit log, the Serpent bay's in the bay log.
    pub(super) fn note_an_add(
        event: On<GameEvent>,
        mut log: ResMut<RefitLog>,
        mut bays: ResMut<BayLog>,
    ) {
        if event.name() != "onadded" {
            return;
        }
        let data = event.info().data.clone().unwrap_or_default();
        info!("start role sandbox: onadded {data}");
        if data["part"].as_str() == Some(TORPEDO_SECTION_ID) {
            bays.added = Some(data);
        } else {
            log.added = Some(data);
        }
    }

    /// The station the start docked the player at.
    fn the_start_station(world: &mut World) -> Entity {
        let id = world.resource::<OpenWorldSession>().start.id.clone();
        body_by_id(world, &id)
            .unwrap_or_else(|| panic!("start role sandbox: the starting station '{id}' stands"))
    }

    /// The player's kinetic PDC sections, by its design.
    fn kinetic_pdcs(world: &World, player: Entity) -> usize {
        world
            .get::<ShipDesignSections>(player)
            .expect("start role sandbox: the player carries its design")
            .0
            .iter()
            .filter(|section| section.config.base.id == PDC_KINETIC_TURRET_SECTION_ID)
            .count()
    }

    /// Every free socket of a live section `offered` fits at, by the Hull
    /// pane's own rule, in design order, as (section id, socket id). The
    /// station's colliders are not read: they can crowd a socket this allows.
    fn free_sockets(
        world: &World,
        player: Entity,
        offered: &SectionConfig,
    ) -> Vec<((String, String), (Vec3, Quat))> {
        let live: BTreeSet<&str> = world
            .get::<Children>(player)
            .into_iter()
            .flatten()
            .filter(|child| world.get::<SectionMarker>(**child).is_some())
            .filter_map(|child| world.get::<EntityId>(*child).map(|id| id.0.as_str()))
            .collect();
        let design = world
            .get::<ShipDesignSections>(player)
            .expect("start role sandbox: the player carries its design");
        let placed: Vec<RefitPlacedSection<'_>> = design
            .0
            .iter()
            .map(|section| RefitPlacedSection {
                position: section.position,
                rotation: section.rotation,
                config: &section.config,
                working: true,
            })
            .collect();
        let live_indices: Vec<usize> = design
            .0
            .iter()
            .enumerate()
            .filter(|(_, section)| live.contains(section.id.as_str()))
            .map(|(index, _)| index)
            .collect();
        let visitor = largest_visitor();
        let mut sockets = Vec::new();
        for &index in &live_indices {
            let section = &design.0[index];
            for point in free_link_points(&placed, index) {
                if let Ok(pose) = section_add_fit(
                    &placed,
                    &live_indices,
                    index,
                    point,
                    offered,
                    MountPose::default(),
                    &[],
                    &visitor,
                ) {
                    sockets.push((
                        (
                            section.id.clone(),
                            section.config.base.link_points[point].id.clone(),
                        ),
                        pose,
                    ));
                }
            }
        }
        sockets
    }

    /// Ask the Hull pane to add the kinetic PDC at the next socket, as the
    /// Add button raises the command, on step frame `frame`.
    fn ask_at_the_next_socket(world: &mut World, frame: u32) {
        let (section, point) = {
            let mut log = world.resource_mut::<RefitLog>();
            let asked = log.asked;
            log.asked += 1;
            log.asked_at = frame;
            log.sockets.get(asked).cloned().unwrap_or_else(|| {
                panic!("start role sandbox: every free socket refused the kinetic PDC")
            })
        };
        info!("start role sandbox: add the kinetic PDC at {section} {point}");
        world.write_message(SectionAddCommand {
            section,
            point,
            prototype: PDC_KINETIC_TURRET_SECTION_ID.to_string(),
            mount: MountPose::default(),
        });
    }

    /// Price the kinetic PDC against the start station's stock and the
    /// player's hold, as the Catalogue tile does: the station sells every
    /// part of it, for `KINETIC_PDC_PRICE_CR`. Record the sockets to ask at,
    /// and give the player the PDC's blueprint, which the role lacks.
    fn price_the_kinetic_pdc(world: &mut World) {
        let nodes = world
            .resource::<GameResearchTree>()
            .closure(&"base/pdc_ammo".into());
        world.resource_mut::<PlayerResearch>().done.extend(nodes);
        let player = the_player(world).expect("start role sandbox: one player ship");
        let station = the_start_station(world);
        let offered = world
            .resource::<GameSections>()
            .get_section(PDC_KINETIC_TURRET_SECTION_ID)
            .expect("start role sandbox: the catalogue has the kinetic PDC")
            .clone();
        let stock = world
            .get::<ShipInventory>(station)
            .expect("start role sandbox: the start station carries a hold")
            .clone();
        let station_cr = world
            .get::<ShipCredits>(station)
            .expect("start role sandbox: the start station carries a balance")
            .0;
        let own = world
            .get::<ShipInventory>(player)
            .expect("start role sandbox: the player carries a hold")
            .clone();
        let player_cr = world
            .get::<ShipCredits>(player)
            .expect("start role sandbox: the player carries a balance")
            .0;
        let stocked: Vec<(String, u32)> = stock
            .stacks()
            .map(|(item, count)| (item.to_string(), count))
            .collect();
        let payment = plan_recipe_payment(
            world.resource::<GameItems>(),
            &offered.base.build,
            &stock,
            station_cr,
            &own,
            player_cr,
        )
        .unwrap_or_else(|refusal| {
            panic!(
                "start role sandbox: the start station cannot sell a kinetic PDC: {refusal:?}; \
                 it stocks {stocked:?}, the player holds {:?} and {player_cr} cr",
                own.stacks().collect::<Vec<_>>()
            )
        });
        let from_hold: BTreeMap<&str, u32> = payment
            .from_hold
            .iter()
            .map(|(item, count)| (item.as_str(), *count))
            .collect();
        assert_eq!(
            from_hold,
            BTreeMap::from(KINETIC_PDC_FROM_HOLD),
            "start role sandbox: the add takes the kit's frame and a panel"
        );
        let bought: BTreeMap<&str, u32> = payment
            .bought
            .iter()
            .map(|(item, count)| (item.as_str(), *count))
            .collect();
        assert_eq!(
            bought,
            BTreeMap::from(KINETIC_PDC_BOUGHT),
            "start role sandbox: the add buys the whole recipe from the station"
        );
        assert_eq!(
            payment.price_cr, KINETIC_PDC_PRICE_CR,
            "start role sandbox: the kinetic PDC's price at the start"
        );
        info!(
            "start role sandbox: the start station sells the kinetic PDC for {} cr, buying \
             {bought:?} from its stock {stocked:?}; the player has {player_cr} cr",
            payment.price_cr
        );
        let sockets = free_sockets(world, player, &offered);
        assert!(
            !sockets.is_empty(),
            "start role sandbox: the kinetic PDC fits at a free socket of the hull"
        );
        let pdcs = kinetic_pdcs(world, player);
        let mut log = world.resource_mut::<RefitLog>();
        log.player_cr = player_cr;
        log.station_cr = station_cr;
        log.stocked = payment
            .bought
            .keys()
            .map(|item| (item.clone(), stock.count(item)))
            .collect();
        log.held = payment
            .from_hold
            .keys()
            .map(|item| (item.clone(), own.count(item)))
            .collect();
        log.pdcs = pdcs;
        log.sockets = sockets.into_iter().map(|(socket, _)| socket).collect();
    }

    /// Ask at the first socket, then at the next whenever an ask has put no
    /// kinetic PDC in the design within `ADD_FRAMES`: the Hull pane refused
    /// it, with the reason on its note line. The station and the hulls parked
    /// at it can crowd a socket the fit alone allows.
    fn add_at_a_free_socket(world: &mut World, _elapsed: f32, frame: u32) {
        let player = the_player(world).expect("start role sandbox: one player ship");
        let log = world.resource::<RefitLog>();
        if log.asked == 0 {
            ask_at_the_next_socket(world, frame);
            return;
        }
        if kinetic_pdcs(world, player) > log.pdcs || frame < log.asked_at + ADD_FRAMES {
            return;
        }
        warn!("start role sandbox: the add was refused");
        ask_at_the_next_socket(world, frame);
    }

    fn add_reported(world: &World) -> bool {
        world.resource::<RefitLog>().added.is_some()
    }

    /// The add moved exactly the priced parts and credits from the start
    /// station to the player, and the player's design carries one more
    /// kinetic PDC.
    fn assert_the_add(world: &mut World) {
        let player = the_player(world).expect("start role sandbox: one player ship");
        let station = the_start_station(world);
        let log = world.resource::<RefitLog>();
        let added = log
            .added
            .as_ref()
            .expect("start role sandbox: the add reported");
        assert_eq!(
            added["part"].as_str(),
            Some(PDC_KINETIC_TURRET_SECTION_ID),
            "start role sandbox: the added part: {added}"
        );
        assert_eq!(
            added["price_cr"].as_u64(),
            Some(u64::from(KINETIC_PDC_PRICE_CR)),
            "start role sandbox: the price paid: {added}"
        );
        let player_cr = world
            .get::<ShipCredits>(player)
            .expect("start role sandbox: the player carries a balance")
            .0;
        let station_cr = world
            .get::<ShipCredits>(station)
            .expect("start role sandbox: the start station carries a balance")
            .0;
        assert_eq!(
            player_cr,
            log.player_cr - KINETIC_PDC_PRICE_CR,
            "start role sandbox: the player paid the price"
        );
        assert_eq!(
            station_cr,
            log.station_cr + KINETIC_PDC_PRICE_CR,
            "start role sandbox: the station earned the price"
        );
        let stock = world
            .get::<ShipInventory>(station)
            .expect("start role sandbox: the start station carries a hold");
        let mut moved = Vec::new();
        for (item, count) in KINETIC_PDC_BOUGHT {
            let item = ItemDesignId::from(item);
            let before = log.stocked[&item];
            let after = stock.count(&item);
            assert_eq!(
                after + count,
                before,
                "start role sandbox: the station sold {count} {item}: {before} -> {after}"
            );
            moved.push((item.to_string(), before, after));
        }
        let hold = world
            .get::<ShipInventory>(player)
            .expect("start role sandbox: the player carries a hold");
        for (item, count) in KINETIC_PDC_FROM_HOLD {
            let item = ItemDesignId::from(item);
            let before = log.held[&item];
            let after = hold.count(&item);
            assert_eq!(
                after + count,
                before,
                "start role sandbox: the hold gave {count} {item}: {before} -> {after}"
            );
            moved.push((item.to_string(), before, after));
        }
        assert_eq!(
            kinetic_pdcs(world, player),
            log.pdcs + 1,
            "start role sandbox: the design carries one more kinetic PDC"
        );
        info!(
            "start role sandbox: PASS the start station sold a kinetic PDC as {} at {} {} for \
             {} cr: player {} -> {player_cr} cr, station {} -> {station_cr} cr, stock \
             (item, before, after) {moved:?}",
            added["section"],
            added["at"],
            added["point"],
            KINETIC_PDC_PRICE_CR,
            log.player_cr,
            log.station_cr
        );
    }

    /// The Serpent bays in the player's design.
    fn serpent_bays(world: &World, player: Entity) -> usize {
        world
            .get::<ShipDesignSections>(player)
            .expect("start role sandbox: the player carries its design")
            .0
            .iter()
            .filter(|section| section.config.base.id == TORPEDO_SECTION_ID)
            .count()
    }

    /// The Serpent bay in the section catalogue.
    fn serpent_bay(world: &World) -> SectionConfig {
        world
            .resource::<GameSections>()
            .get_section(TORPEDO_SECTION_ID)
            .expect("start role sandbox: the catalogue has the Serpent bay")
            .clone()
    }

    /// The Place gate for the Serpent bay at `pose` on the live start
    /// station: [`plan_section_add`] with the player's fitting at its tier,
    /// its services, stock and balance, and the player's hold and balance. No bound key is passed:
    /// a torpedo bay takes the first bay's keys and never refuses on them.
    fn bay_gate(
        world: &mut World,
        pose: (Vec3, Quat),
    ) -> Result<SectionAddPlan, SectionAddRefusalType> {
        let player = the_player(world).expect("start role sandbox: one player ship");
        let station = the_start_station(world);
        let offered = serpent_bay(world);
        let builds = world
            .get::<StationBuilds>(station)
            .expect("start role sandbox: the start station carries its builds")
            .0
            .clone();
        let offers = world
            .get::<StationServices>(station)
            .expect("start role sandbox: the start station carries its services")
            .offers(StationServiceType::Refit);
        let stock = world
            .get::<ShipInventory>(station)
            .expect("start role sandbox: the start station carries a hold")
            .clone();
        let station_cr = world
            .get::<ShipCredits>(station)
            .expect("start role sandbox: the start station carries a balance")
            .0;
        let own = world
            .get::<ShipInventory>(player)
            .expect("start role sandbox: the player carries a hold")
            .clone();
        let own_cr = world
            .get::<ShipCredits>(player)
            .expect("start role sandbox: the player carries a balance")
            .0;
        let tier = CraftTierType::at_advancement(
            world
                .get::<StationAdvancement>(station)
                .expect("start role sandbox: the start station carries its advancement")
                .0,
        );
        let fitting = SectionFitting::at(
            world.resource::<GameResearchTree>(),
            world.resource::<PlayerResearch>(),
            tier,
            false,
        );
        plan_section_add(
            world.resource::<GameItems>(),
            &offered,
            Ok(pose),
            std::iter::empty(),
            Some(StationPartner {
                offers,
                builds: &builds,
                stock: &stock,
                credits_cr: station_cr,
                station_hull: false,
            }),
            &fitting,
            &own,
            own_cr,
        )
    }

    /// Measure the start station and the fitted bay, put one bay recipe of
    /// parts in the hold (the disclosed fixture), and check the Place gate
    /// refuses the bay as `NotResearched` with the payment and the fit allowed.
    fn measure_the_bay_gate(world: &mut World) {
        let player = the_player(world).expect("start role sandbox: one player ship");
        let station = the_start_station(world);
        let id = world.resource::<OpenWorldSession>().start.id.clone();
        let node = ResearchNodeDesignId::from(TORPEDO_BAYS_NODE);
        let advancement = world
            .get::<StationAdvancement>(station)
            .expect("start role sandbox: the start station carries its advancement")
            .0;
        let research = world
            .get::<StationResearch>(station)
            .expect("start role sandbox: the start station carries its research")
            .0
            .clone();
        let tier = CraftTierType::at_advancement(advancement);
        let builds = world
            .get::<StationBuilds>(station)
            .expect("start role sandbox: the start station carries its builds")
            .0
            .clone();
        info!(
            "start role sandbox: the start station {id:?} stands at advancement {advancement:.3}, \
             tier {tier:?}, holds {research:?} and builds {builds:?}"
        );
        assert!(
            !research.contains(&node),
            "start role sandbox: the start station holds {TORPEDO_BAYS_NODE}"
        );
        assert!(
            !builds.iter().any(|built| built == TORPEDO_SECTION_ID),
            "start role sandbox: the start station builds the Serpent bay"
        );
        assert!(
            !world.resource::<PlayerResearch>().holds(&node),
            "start role sandbox: the military start holds {TORPEDO_BAYS_NODE}"
        );
        let bays = serpent_bays(world, player);
        assert_eq!(
            bays, 1,
            "start role sandbox: the military hull starts with its fitted Serpent bay"
        );
        let bay = world
            .get::<ShipDesignSections>(player)
            .expect("start role sandbox: the player carries its design")
            .0
            .iter()
            .find(|section| section.config.base.id == TORPEDO_SECTION_ID)
            .map(|section| section.id.clone())
            .expect("start role sandbox: the design has the bay");
        let live = world
            .get::<Children>(player)
            .into_iter()
            .flatten()
            .filter(|child| world.get::<TorpedoSectionMarker>(**child).is_some())
            .any(|child| world.get::<EntityId>(*child).is_some_and(|id| id.0 == bay));
        assert!(live, "start role sandbox: the fitted bay '{bay}' is live");
        let offered = serpent_bay(world);
        world.resource_scope(|world, items: Mut<GameItems>| {
            let mut hold = world
                .get_mut::<ShipInventory>(player)
                .expect("start role sandbox: the player carries a hold");
            for (item, count) in &offered.base.build.parts {
                hold.add(&items, item, *count);
            }
        });
        let own = world
            .get::<ShipInventory>(player)
            .expect("start role sandbox: the player carries a hold")
            .clone();
        let player_cr = world
            .get::<ShipCredits>(player)
            .expect("start role sandbox: the player carries a balance")
            .0;
        let stock = world
            .get::<ShipInventory>(station)
            .expect("start role sandbox: the start station carries a hold")
            .clone();
        let station_cr = world
            .get::<ShipCredits>(station)
            .expect("start role sandbox: the start station carries a balance")
            .0;
        let payment = plan_recipe_payment(
            world.resource::<GameItems>(),
            &offered.base.build,
            &stock,
            station_cr,
            &own,
            player_cr,
        )
        .unwrap_or_else(|refusal| {
            panic!("start role sandbox: the bay's recipe cannot be paid: {refusal:?}")
        });
        assert_eq!(
            payment.from_hold, offered.base.build.parts,
            "start role sandbox: the hold pays every part of the bay"
        );
        let sockets = free_sockets(world, player, &offered);
        let (_, pose) = sockets
            .first()
            .cloned()
            .expect("start role sandbox: the Serpent bay fits at a free socket of the hull");
        let gate = bay_gate(world, pose);
        assert!(
            matches!(
                gate,
                Err(SectionAddRefusalType::Blueprint(
                    SectionFitRefusalType::NotResearched
                ))
            ),
            "start role sandbox: the Place gate refuses the bay as not researched: {gate:?}"
        );
        info!(
            "start role sandbox: PASS the military hull carries its fitted bay '{bay}'; with \
             {} cr and the parts in the hold the Place gate refuses another as {gate:?} at {} \
             free sockets",
            player_cr,
            sockets.len()
        );
        let mut log = world.resource_mut::<BayLog>();
        log.bays = bays;
        log.player_cr = player_cr;
        log.held = offered
            .base
            .build
            .parts
            .keys()
            .map(|item| (item.clone(), own.count(item)))
            .collect();
        log.sockets = sockets.into_iter().map(|(socket, _)| socket).collect();
    }

    /// Ask the Hull pane to add the Serpent bay at socket `index`, as the
    /// Add button raises the command, on step frame `frame`.
    fn ask_bay_at(world: &mut World, index: usize, frame: u32) {
        let (section, point) = {
            let mut log = world.resource_mut::<BayLog>();
            log.asked = index + 1;
            log.asked_at = frame;
            log.sockets[index].clone()
        };
        info!("start role sandbox: add the Serpent bay at {section} {point}");
        world.write_message(SectionAddCommand {
            section,
            point,
            prototype: TORPEDO_SECTION_ID.to_string(),
            mount: MountPose::default(),
        });
    }

    /// Ask at every free socket, one each `ADD_FRAMES`: with no Torpedo bays
    /// research no ask may add a bay.
    fn ask_the_bay_everywhere(world: &mut World, _elapsed: f32, frame: u32) {
        let player = the_player(world).expect("start role sandbox: one player ship");
        let log = world.resource::<BayLog>();
        let (bays, asked, asked_at, sockets) =
            (log.bays, log.asked, log.asked_at, log.sockets.len());
        assert_eq!(
            serpent_bays(world, player),
            bays,
            "start role sandbox: a Serpent bay was placed with no Torpedo bays research"
        );
        if asked > 0 && frame < asked_at + ADD_FRAMES {
            return;
        }
        if asked == sockets {
            world.resource_mut::<BayLog>().refused = true;
            return;
        }
        ask_bay_at(world, asked, frame);
    }

    /// Every refused ask changed nothing: no bay, no event, no part or
    /// credit moved.
    fn assert_the_refusals(world: &mut World) {
        let player = the_player(world).expect("start role sandbox: one player ship");
        let log = world.resource::<BayLog>();
        assert_eq!(serpent_bays(world, player), log.bays);
        assert!(
            log.added.is_none(),
            "start role sandbox: a refused bay fired OnAdded: {:?}",
            log.added
        );
        let player_cr = world
            .get::<ShipCredits>(player)
            .expect("start role sandbox: the player carries a balance")
            .0;
        assert_eq!(
            player_cr, log.player_cr,
            "start role sandbox: a refused bay moved credits"
        );
        let hold = world
            .get::<ShipInventory>(player)
            .expect("start role sandbox: the player carries a hold");
        for (item, before) in &log.held {
            assert_eq!(
                hold.count(item),
                *before,
                "start role sandbox: a refused bay took {item}"
            );
        }
        info!(
            "start role sandbox: PASS {} refused Serpent bay asks added no bay and moved no \
             part or credit",
            log.asked
        );
    }

    /// The disclosed fixtures: the start station holds Torpedo bays, and its
    /// builds are queued again from its set, as at its spawn; the gate still
    /// refuses the bay. Then the player holds Torpedo bays.
    fn grant_the_station_torpedo_bays(world: &mut World) {
        let station = the_start_station(world);
        let mut research = world
            .get_mut::<StationResearch>(station)
            .expect("start role sandbox: the start station carries its research");
        research
            .0
            .insert(ResearchNodeDesignId::from(TORPEDO_BAYS_NODE));
        let research = research.clone();
        let mut commands = world.commands();
        queue_station_builds(&mut commands.entity(station), &research);
        world.flush();
        world.resource_mut::<BayLog>().asked = 0;
        let player = the_player(world).expect("start role sandbox: one player ship");
        let offered = serpent_bay(world);
        let (_, pose) = free_sockets(world, player, &offered)
            .first()
            .cloned()
            .expect("start role sandbox: the Serpent bay still fits");
        let gate = bay_gate(world, pose);
        assert!(
            matches!(
                gate,
                Err(SectionAddRefusalType::Blueprint(
                    SectionFitRefusalType::NotResearched
                ))
            ),
            "start role sandbox: a station that builds the bay gives no blueprint: {gate:?}"
        );
        info!("start role sandbox: PASS the station builds the bay and the gate refuses it");
        let nodes = world
            .resource::<GameResearchTree>()
            .closure(&TORPEDO_BAYS_NODE.into());
        world.resource_mut::<PlayerResearch>().done.extend(nodes);
    }

    fn station_builds_the_bay(world: &World) -> bool {
        world
            .try_query_filtered::<&StationBuilds, With<StationMarker>>()
            .is_some_and(|mut builds| {
                builds
                    .iter(world)
                    .any(|builds| builds.0.iter().any(|built| built == TORPEDO_SECTION_ID))
            })
    }

    /// With the player's Torpedo bays the Place gate allows the bay at a T2
    /// station, and the same command at the refused sockets, in order, adds
    /// one. A start station below T2 first refuses it as above its tier, and
    /// is then raised.
    fn add_the_bay_where_refused(world: &mut World, _elapsed: f32, frame: u32) {
        let log = world.resource::<BayLog>();
        let (asked, asked_at, sockets) = (log.asked, log.asked_at, log.sockets.len());
        if log.added.is_some() || (asked > 0 && frame < asked_at + ADD_FRAMES) {
            return;
        }
        let station = the_start_station(world);
        let tier = CraftTierType::at_advancement(
            world
                .get::<StationAdvancement>(station)
                .expect("start role sandbox: the start station carries its advancement")
                .0,
        );
        let player = the_player(world).expect("start role sandbox: one player ship");
        let offered = serpent_bay(world);
        if tier < CraftTierType::T2 {
            if asked == 0 {
                let (_, pose) = free_sockets(world, player, &offered)
                    .first()
                    .cloned()
                    .expect("start role sandbox: the Serpent bay still fits");
                let gate = bay_gate(world, pose);
                assert!(
                    matches!(
                        gate,
                        Err(SectionAddRefusalType::Blueprint(
                            SectionFitRefusalType::AboveTier {
                                needs: CraftTierType::T2,
                                fits: CraftTierType::T1,
                            }
                        ))
                    ),
                    "start role sandbox: a T1 station refuses the T2 bay: {gate:?}"
                );
                ask_bay_at(world, 0, frame);
            } else {
                assert_the_refusals(world);
                // A walk fixture, not a game rule: no play raises a public
                // station's advancement.
                world
                    .entity_mut(station)
                    .insert(StationAdvancement(CraftTierType::T2.floor()));
                world.resource_mut::<BayLog>().asked = 0;
            }
            return;
        }
        if asked == 0 {
            let (_, pose) = free_sockets(world, player, &offered)
                .first()
                .cloned()
                .expect("start role sandbox: the Serpent bay still fits");
            let gate = bay_gate(world, pose);
            assert!(
                gate.is_ok(),
                "start role sandbox: with Torpedo bays the Place gate allows the bay: {gate:?}"
            );
        }
        assert!(
            asked < sockets,
            "start role sandbox: with Torpedo bays every refused socket refused the bay again"
        );
        ask_bay_at(world, asked, frame);
    }

    fn bay_reported(world: &World) -> bool {
        world.resource::<BayLog>().added.is_some()
    }

    /// The bay add took its parts from the hold, paid its work, and put one
    /// more Serpent bay in the design at a socket the gate refused before.
    fn assert_the_bay_add(world: &mut World) {
        let player = the_player(world).expect("start role sandbox: one player ship");
        let offered = serpent_bay(world);
        let log = world.resource::<BayLog>();
        let added = log
            .added
            .as_ref()
            .expect("start role sandbox: the bay add reported");
        assert_eq!(
            serpent_bays(world, player),
            log.bays + 1,
            "start role sandbox: the design carries one more Serpent bay"
        );
        let player_cr = world
            .get::<ShipCredits>(player)
            .expect("start role sandbox: the player carries a balance")
            .0;
        assert_eq!(
            added["price_cr"].as_u64(),
            Some(u64::from(offered.base.build.credits)),
            "start role sandbox: the bay's price is its work: {added}"
        );
        assert_eq!(
            player_cr,
            log.player_cr - offered.base.build.credits,
            "start role sandbox: the player paid the bay's work"
        );
        let hold = world
            .get::<ShipInventory>(player)
            .expect("start role sandbox: the player carries a hold");
        for (item, count) in &offered.base.build.parts {
            assert_eq!(
                hold.count(item) + count,
                log.held[item],
                "start role sandbox: the hold gave {count} {item}"
            );
        }
        let (section, point) = &log.sockets[log.asked - 1];
        info!(
            "start role sandbox: PASS with the player's Torpedo bays the start station placed a \
             Serpent bay as {} at {section} {point}, a socket refused without it, for {} cr",
            added["section"], offered.base.build.credits
        );
    }

    /// Whether the player ship is docked.
    fn player_docked(world: &World) -> bool {
        world
            .try_query_filtered::<(), (With<PlayerSpaceshipMarker>, With<DockedShip>)>()
            .is_some_and(|mut docked| docked.iter(world).next().is_some())
    }

    /// Let go of the starting station, as the Dock key does while docked: a
    /// docked ship cannot jettison.
    fn let_go_of_the_start(world: &mut World) {
        let player = the_player(world).expect("start role sandbox: one player ship");
        world.trigger(DockingReleaseRequest { entity: player });
    }

    /// The kit's last item: the one the smoke jettisons. The refit beat
    /// takes the kit's frame and a panel, and no add takes the last item.
    fn last_kit_item(world: &World) -> ItemDesignId {
        let id = world.resource::<Sandbox>().role.clone();
        world
            .resource::<GameStartRoles>()
            .get_role(&StartRoleDesignId::from(id.as_str()))
            .and_then(|role| role.kit.stock.stacks().last().map(|(item, _)| item.clone()))
            .unwrap_or_else(|| panic!("start role sandbox: '{id}' starts with an empty hold"))
    }

    /// Jettison one unit of the kit's last item through the player's first
    /// intake, as the Inventory pane's Jettison applies its plan.
    fn jettison_one_item(world: &mut World) {
        let player = the_player(world).expect("start role sandbox: one player ship");
        let mut q_intakes =
            world.query_filtered::<(Entity, &ChildOf), With<CargoIntakeSectionMarker>>();
        let intake = q_intakes
            .iter(world)
            .find(|(_, parent)| parent.parent() == player)
            .map(|(intake, _)| intake)
            .expect("start role sandbox: the player hull has an intake");
        let item = last_kit_item(world);
        let own = world
            .get::<ShipInventory>(player)
            .expect("start role sandbox: the player carries a hold")
            .clone();
        let plan = plan_item_jettison(
            world.resource::<GameItems>(),
            world.get::<DockedShip>(player).is_some(),
            true,
            None,
            &item,
            Some(1),
            &own,
        )
        .unwrap_or_else(|refusal| panic!("start role sandbox: jettison refused: {refusal:?}"));
        world
            .get_mut::<ShipInventory>(player)
            .expect("start role sandbox: the player carries a hold")
            .remove(&item, plan.count);
        world
            .entity_mut(intake)
            .insert(CargoIntakeEjectionQueue(plan.canisters.into()));
    }

    /// The panel logged the jettison: one unit of the kit's last item.
    fn jettison_logged(world: &World) -> bool {
        let item = last_kit_item(world).to_string();
        world
            .resource::<IntakeLog>()
            .last_jettison
            .as_ref()
            .is_some_and(|contents| *contents == [(item.clone(), 1)])
    }

    /// The smoke walk: the world streams in, the start is the role's, the
    /// start docks the player, the military start buys a kinetic PDC from
    /// the station and proves its Serpent bay gate, the player lets go, one item leaves the intake and the
    /// panel logs it, and a frame of it with the diagnostics up is shot.
    pub(super) fn script(shot: &str, role: &str) -> AutopilotPlugin<GameStates> {
        let name = shot.to_string();
        let mut script = AutopilotPlugin::<GameStates>::new()
            .step("start role sandbox: the window streams in")
            .until(Arc::new(ready))
            .diagnose(|world| format!("{:?}", world.get_resource::<Sandbox>()))
            .deadline(SETUP_SECS)
            .add()
            .step("start role sandbox: check the start")
            .on_enter(assert_the_start)
            .add()
            .step("start role sandbox: the start docks the player at its starting station")
            .until(Arc::new(player_docked))
            .deadline(SETUP_SECS)
            .add();
        if role == REFIT_ROLE {
            script = script
                .step("start role sandbox: buy a kinetic PDC from the starting station")
                .on_enter(price_the_kinetic_pdc)
                .each(add_at_a_free_socket)
                .until(Arc::new(add_reported))
                .diagnose(|world| format!("{:?}", world.get_resource::<RefitLog>()))
                .deadline(ADD_SECS)
                .add()
                .step("start role sandbox: check the add")
                .on_enter(assert_the_add)
                .add()
                .step("start role sandbox: measure the torpedo gate at the starting station")
                .on_enter(measure_the_bay_gate)
                .add()
                .step("start role sandbox: ask for a Serpent bay at every free socket")
                .each(ask_the_bay_everywhere)
                .until(Arc::new(|world: &World| world.resource::<BayLog>().refused))
                .diagnose(|world| format!("{:?}", world.get_resource::<BayLog>()))
                .deadline(BAY_REFUSAL_SECS)
                .add()
                .step("start role sandbox: check every bay ask was refused")
                .on_enter(assert_the_refusals)
                .add()
                .step("start role sandbox: the station, then the player, holds Torpedo bays")
                .on_enter(grant_the_station_torpedo_bays)
                .until(Arc::new(station_builds_the_bay))
                .deadline(ADD_SECS)
                .add()
                .step("start role sandbox: add the Serpent bay at a refused socket")
                .each(add_the_bay_where_refused)
                .until(Arc::new(bay_reported))
                .diagnose(|world| format!("{:?}", world.get_resource::<BayLog>()))
                .deadline(BAY_REFUSAL_SECS)
                .add()
                .step("start role sandbox: check the bay add")
                .on_enter(assert_the_bay_add)
                .add();
        }
        script
            .step("start role sandbox: let go of the starting station")
            .on_enter(let_go_of_the_start)
            .until(Arc::new(|world: &World| !player_docked(world)))
            .deadline(UNDOCK_SECS)
            .add()
            .step("start role sandbox: jettison one kit item")
            .on_enter(jettison_one_item)
            .until(Arc::new(jettison_logged))
            .diagnose(|world| format!("{:?}", world.get_resource::<IntakeLog>()))
            .deadline(JETTISON_SECS)
            .add()
            .step("start role sandbox: settle")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("start role sandbox: shoot the start")
            .on_enter(move |world: &mut World| shoot(world, &name))
            .until(shot_written(shot))
            .deadline(SHOT_SECS)
            .add()
    }
}
