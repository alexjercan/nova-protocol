//! goto_round_hulls_sandbox: a GOTO leg flies round the ships and stations
//! on its line, and the Map's GOTO line bends round them before the hull
//! turns.
//!
//! The player's hull is the tender from `shared/docking_pair.rs`. It starts
//! in a void with three hulls dead ahead on one line:
//!
//! | What | Fixture |
//! | - | - |
//! | `BLOCKER` | the shipped waystation, Neutral, 1.5 km ahead |
//! | `PARKED` | a tender hull, Neutral, nobody at its helm, 3 km ahead |
//! | `DEPOT` | the shipped waystation, Neutral, 4.5 km ahead: the GOTO target |
//!
//! What to do:
//!
//! 1. hold Ctrl on the depot to lock it;
//! 2. press G: the GOTO leg bends round the blocker and the parked ship, and
//!    flies straight onto the depot, which is its target and never an
//!    obstacle;
//! 3. TAB, Map: the GOTO line bends round the blocker before the hull turns.
//!
//! The diagnostics layer (F3) is on at start. The panel shows the daylight
//! between the tender's hull envelope and each other hull's envelope, now and
//! the least seen since the start. A positive number is a gap; zero or less
//! is an envelope overlap.
//!
//! ```text
//! nix develop --command cargo run --example goto_round_hulls_sandbox --features debug
//! ```
//!
//! No deadline ends the run unless `NOVA_AUTOPILOT=1` is set. Then a smoke
//! walk locks the depot, presses G, waits for a held corner, opens the Map
//! and asserts the predicted line leaves the straight chord by more than the
//! blocker's envelope, flies the leg to completion, and asserts every hull's
//! least daylight stayed positive. `NOVA_CAPTURE=1` shoots the Map as
//! `goto-round-hulls-map-<theme>.png` in the phosphor and the hardware theme.

#[path = "shared/docking_pair.rs"]
#[expect(dead_code, reason = "the sandbox flies the tender and never the spar")]
mod docking_pair;
#[path = "../shared/waystation.rs"]
mod waystation;

use avian3d::prelude::{ComputedCenterOfMass, PhysicsSystems, Position, Rotation};
use bevy::prelude::*;
use diagnostics::{DiagnosticsPanel, DiagnosticsSystems};
use nova_protocol::{nova_debug::diagnostics, prelude::*};

/// The scenario id and name of the hull the player flies.
const PLAYER_ID: &str = "player_spaceship";
const PLAYER_NAME: &str = "Tender";
/// The station dead on the line, meters.
const BLOCKER_ID: &str = "blocker";
const BLOCKER_NAME: &str = "BLOCKER";
const BLOCKER_POSITION: Meters3 = Meters3::new(0.0, 0.0, -1_500.0);
/// The parked ship dead on the line, meters.
const PARKED_ID: &str = "parked";
const PARKED_NAME: &str = "PARKED";
const PARKED_POSITION: Meters3 = Meters3::new(0.0, 0.0, -3_000.0);
/// The GOTO target at the end of the line, meters.
const DEPOT_ID: &str = "depot";
const DEPOT_NAME: &str = "DEPOT";
const DEPOT_POSITION: Meters3 = Meters3::new(0.0, 0.0, -4_500.0);

/// The intro line.
const INTRO: &str =
    "Lock the DEPOT (hold Ctrl), GOTO (G): the leg bends round the ships and stations on its line.";

/// How far the game clock may advance in one frame of the harnessed walk: a
/// software-rendered frame costs seconds, and the default clamp would make
/// the leg take hours of real time.
const WALK_MAX_DELTA: std::time::Duration = std::time::Duration::from_secs(2);

fn main() -> bevy::app::AppExit {
    let mut app = AppBuilder::new()
        .with_game_plugins(round_hulls_plugin)
        .build();
    app.add_plugins(diagnostics::DiagnosticsHintPlugin::new(INTRO));
    app.add_systems(
        PostUpdate,
        draw_the_daylight
            .in_set(DiagnosticsSystems)
            .run_if(in_state(GameStates::Playing)),
    );

    if std::env::var_os("NOVA_AUTOPILOT").is_some() {
        app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
            bevy::ecs::error::panic,
        ));
        app.add_systems(Startup, force_capture_resolution);
        app.add_systems(First, hold_the_walk_clock.before(bevy::time::TimeSystems));
    }
    app.add_plugins(smoke::script());

    app.run()
}

fn round_hulls_plugin(app: &mut App) {
    app.init_resource::<Clearance>();
    app.add_observer(note_a_completion);
    app.add_systems(OnEnter(GameAssetsStates::Loaded), load_the_void);
    // Once a fixed step, after the solver: the leg is flown in
    // `FixedUpdate`, and a rendered frame on a software GPU holds many steps.
    app.add_systems(
        FixedPostUpdate,
        census_the_daylight
            .after(PhysicsSystems::Last)
            .run_if(in_state(GameStates::Playing)),
    );
}

/// Held every frame: a scenario load hands `Time<Virtual>` back at its
/// default.
fn hold_the_walk_clock(mut time: ResMut<Time<Virtual>>) {
    if time.max_delta() != WALK_MAX_DELTA {
        time.set_max_delta(WALK_MAX_DELTA);
    }
}

/// A ship scenario object `id` named `name` at `position`.
fn ship(id: &str, name: &str, position: Meters3, ship: SpaceshipConfig) -> ScenarioObjectConfig {
    ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: id.to_string(),
            name: name.to_string(),
            position,
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Spaceship(ship),
    }
}

/// The shipped waystation, living and Neutral, at `position`.
fn waystation(id: &str, name: &str, position: Meters3) -> ScenarioObjectConfig {
    ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: id.to_string(),
            name: name.to_string(),
            position,
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Station(StationConfig {
            look: ShipLook::default(),
            market: None,
            design: StationDesignSource::Prototype("base/block_waystation".into()),
            advancement: waystation::ADVANCEMENT,
            inventory: waystation::stock(),
            credits: waystation::CREDITS,
            allegiance: Allegiance::Neutral,
            derelict: false,
            initial_velocity: MetersPerSecond3::ZERO,
        }),
    }
}

fn load_the_void(mut commands: Commands, game_assets: Res<GameAssets>) {
    let player = ship(
        PLAYER_ID,
        PLAYER_NAME,
        Meters3::ZERO,
        SpaceshipConfig {
            controller: SpaceshipController::Player(PlayerControllerConfig::default()),
            look: ShipLook::styled("base/industrial"),
            design: ShipDesignSource::Inline(docking_pair::tender()),
            ..default()
        },
    );
    let parked = ship(
        PARKED_ID,
        PARKED_NAME,
        PARKED_POSITION,
        SpaceshipConfig {
            controller: SpaceshipController::None,
            look: ShipLook::styled("base/industrial"),
            design: ShipDesignSource::Inline(docking_pair::tender()),
            allegiance: Some(Allegiance::Neutral),
            ..default()
        },
    );
    let mut actions: Vec<EventActionConfig> = [
        player,
        waystation(BLOCKER_ID, BLOCKER_NAME, BLOCKER_POSITION),
        parked,
        waystation(DEPOT_ID, DEPOT_NAME, DEPOT_POSITION),
    ]
    .into_iter()
    .map(EventActionConfig::SpawnScenarioObject)
    .collect();
    for (index, at) in [Meters3::ZERO, BLOCKER_POSITION, DEPOT_POSITION]
        .into_iter()
        .enumerate()
    {
        actions.extend(ThreePointRig::around(&format!("rig_{index}"), at, 1.0).actions());
    }
    commands.trigger(LoadScenario::strict(ScenarioConfig {
        description: "GOTO Round Hulls Sandbox".to_string(),
        events: vec![ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnStart,
            once: None,
            filters: vec![],
            actions,
        }],
        ..ScenarioConfig::new(
            "goto_round_hulls_sandbox".to_string(),
            "GOTO Round Hulls Sandbox".to_string(),
            game_assets.cubemap.clone().into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    }));
}

/// One other hull's daylight to the player's hull, engine units.
#[derive(Clone, Debug)]
struct HullDaylight {
    name: &'static str,
    entity: Entity,
    now: f32,
    least: f32,
}

/// What the census has seen.
#[derive(Resource, Default, Debug)]
struct Clearance {
    hulls: Vec<HullDaylight>,
    /// Whether the player's autopilot has held a detour corner.
    corner_seen: bool,
    /// Whether a GOTO reported complete.
    completed: bool,
}

/// The ship or station root with scenario id `id`, once it has spawned.
fn hull_root(world: &World, id: &str) -> Option<Entity> {
    world
        .try_query_filtered::<(Entity, &EntityId), With<SpaceshipRootMarker>>()
        .and_then(|mut query| {
            query
                .iter(world)
                .find(|(_, found)| found.0 == id)
                .map(|(entity, _)| entity)
        })
}

/// Record the production completion seam reporting a GOTO complete.
fn note_a_completion(
    add: On<Add<PlayerAutopilotCompleted>>,
    q_completed: Query<&PlayerAutopilotCompleted>,
    mut clearance: ResMut<Clearance>,
) {
    let Ok(completed) = q_completed.get(add.entity) else {
        return;
    };
    if matches!(completed.action, AutopilotAction::Goto { .. }) {
        info!("goto_round_hulls_sandbox: the GOTO leg reported complete");
        clearance.completed = true;
    }
}

/// A hull's envelope sphere: its live centre of mass and envelope radius.
fn envelope(
    q_hulls: &Query<(
        &Position,
        &Rotation,
        &ComputedCenterOfMass,
        &HullEnvelopeRadius,
    )>,
    entity: Entity,
) -> Option<(Vec3, f32)> {
    q_hulls
        .get(entity)
        .ok()
        .map(|(position, rotation, com, radius)| (position.0 + rotation.0 * com.0, **radius))
}

/// Once a fixed step: the daylight between the player's hull envelope and
/// every other hull's, and whether a detour corner is held.
fn census_the_daylight(
    mut clearance: ResMut<Clearance>,
    q_player: Query<(Entity, Option<&Autopilot>), With<PlayerSpaceshipMarker>>,
    q_hulls: Query<(
        &Position,
        &Rotation,
        &ComputedCenterOfMass,
        &HullEnvelopeRadius,
    )>,
    q_ids: Query<(Entity, &EntityId), With<SpaceshipRootMarker>>,
) {
    let Ok((player, autopilot)) = q_player.single() else {
        return;
    };
    if autopilot.is_some_and(|autopilot| autopilot.detour.is_some()) {
        clearance.corner_seen = true;
    }
    for (entity, id) in &q_ids {
        let name = match id.0.as_str() {
            BLOCKER_ID => BLOCKER_NAME,
            PARKED_ID => PARKED_NAME,
            DEPOT_ID => DEPOT_NAME,
            _ => continue,
        };
        if clearance.hulls.iter().all(|hull| hull.entity != entity) {
            clearance.hulls.push(HullDaylight {
                name,
                entity,
                now: f32::INFINITY,
                least: f32::INFINITY,
            });
        }
    }
    let Some((at, radius)) = envelope(&q_hulls, player) else {
        return;
    };
    for hull in &mut clearance.hulls {
        let Some((center, hull_radius)) = envelope(&q_hulls, hull.entity) else {
            continue;
        };
        hull.now = at.distance(center) - radius - hull_radius;
        hull.least = hull.least.min(hull.now);
    }
}

/// The panel: each hull's daylight, now and the least seen.
fn draw_the_daylight(mut panel: ResMut<DiagnosticsPanel>, clearance: Res<Clearance>) {
    for hull in &clearance.hulls {
        panel.line(format!(
            "{}: daylight {:.0} m, least {:.0} m",
            hull.name,
            Meters::from_engine(hull.now).get(),
            Meters::from_engine(hull.least).get(),
        ));
    }
    panel.hint("Ctrl", "hold on the depot to lock it");
    panel.hint("G", "GOTO");
    panel.hint("TAB", "the Map: the GOTO line");
}

mod smoke {
    use std::sync::Arc;

    use nova_protocol::{
        nova_debug::harness::{AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS},
        nova_interface::pane::InterfacePaneType,
    };
    use nova_ui::theme::{ActiveUiTheme, SelectedUiTheme, HARDWARE_THEME_ID, PHOSPHOR_THEME_ID};

    use super::*;

    /// Seconds the walk gives the void to load.
    const LOAD_SECS: f32 = 240.0;
    /// Seconds any later beat may stall before the walk fails it.
    const BEAT_SECS: f32 = 240.0;
    /// Seconds the whole leg gets on a software GPU.
    const LEG_SECS: f32 = 600.0;
    /// Frames a state or a theme gets to settle before a shot.
    const SETTLE_FRAMES: u32 = 10;
    /// Frames a lock gets before the GOTO press.
    const LOCK_FRAMES: u32 = 5;
    /// The themes the Map is shot in, by id and file tag.
    const THEMES: [(&str, &str); 2] = [
        (PHOSPHOR_THEME_ID, "phosphor"),
        (HARDWARE_THEME_ID, "hardware"),
    ];

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    fn player(world: &World) -> Option<Entity> {
        world
            .try_query_filtered::<Entity, With<PlayerSpaceshipMarker>>()
            .and_then(|mut query| query.iter(world).next())
    }

    /// Every hull is up and measured, and the census has found the three.
    fn staged(world: &World) -> bool {
        let measured = |entity: Option<Entity>| {
            entity.is_some_and(|entity| {
                world.get::<HullEnvelopeRadius>(entity).is_some()
                    && world.get::<ComputedCenterOfMass>(entity).is_some()
            })
        };
        measured(player(world))
            && [BLOCKER_ID, PARKED_ID, DEPOT_ID]
                .into_iter()
                .all(|id| measured(hull_root(world, id)))
            && world
                .get_resource::<Clearance>()
                .is_some_and(|clearance| clearance.hulls.len() == 3)
    }

    fn corner_held(world: &World) -> bool {
        player(world)
            .and_then(|player| world.get::<Autopilot>(player))
            .is_some_and(|autopilot| autopilot.detour.is_some())
    }

    fn the_map_shows(world: &World) -> bool {
        world
            .get_resource::<State<PauseStates>>()
            .is_some_and(|pause| *pause.get() == PauseStates::Interface)
            && world
                .get_resource::<InterfacePaneType>()
                .is_some_and(|shown| *shown == InterfacePaneType::Map)
    }

    /// The perpendicular distance from `point` to the line through `start`
    /// and `end`.
    fn chord_deviation(point: Vec3, start: Vec3, end: Vec3) -> f32 {
        let Ok(direction) = Dir3::new(end - start) else {
            return point.distance(start);
        };
        let along = (point - start).dot(*direction);
        point.distance(start + *direction * along)
    }

    /// The widest the published GOTO line leaves the straight chord from the
    /// tender's start to the depot, engine units.
    fn route_bend(world: &World) -> Option<f32> {
        let player = player(world)?;
        let prediction = world.get::<FlightPrediction>(player)?;
        let depot = hull_root(world, DEPOT_ID)?;
        let end = world.get::<Position>(depot)?.0;
        (prediction.points.len() >= 2).then(|| {
            prediction
                .points
                .iter()
                .map(|&point| chord_deviation(point, Vec3::ZERO, end))
                .fold(0.0, f32::max)
        })
    }

    fn blocker_envelope(world: &World) -> f32 {
        hull_root(world, BLOCKER_ID)
            .and_then(|blocker| world.get::<HullEnvelopeRadius>(blocker))
            .map_or(f32::INFINITY, |radius| **radius)
    }

    /// The Map's GOTO line bends round the blocker: it leaves the chord by
    /// more than the blocker's whole envelope.
    fn the_line_bends(world: &World) -> bool {
        route_bend(world).is_some_and(|bend| bend > blocker_envelope(world))
    }

    fn check_the_bend(world: &mut World) {
        let bend = route_bend(world).expect("goto_round_hulls_sandbox: the Map has a GOTO line");
        let envelope = blocker_envelope(world);
        assert!(
            bend > envelope,
            "goto_round_hulls_sandbox: the GOTO line leaves the chord by {bend:.1} u, inside the \
             blocker's {envelope:.1} u envelope"
        );
        info!(
            "goto_round_hulls_sandbox: PASS the Map GOTO line bends {:.0} m off the chord, the \
             blocker's envelope is {:.0} m",
            Meters::from_engine(bend).get(),
            Meters::from_engine(envelope).get(),
        );
    }

    fn check_the_daylight(world: &mut World) {
        let margin = world.resource::<FlightSettings>().avoid_margin;
        let clearance = world.resource::<Clearance>();
        assert!(
            clearance.corner_seen,
            "goto_round_hulls_sandbox: the GOTO never held a detour corner"
        );
        for hull in &clearance.hulls {
            info!(
                "goto_round_hulls_sandbox: least envelope daylight to {} is {:.0} m (avoid margin \
                 {:.0} m)",
                hull.name,
                Meters::from_engine(hull.least).get(),
                Meters::from_engine(margin).get(),
            );
            if hull.name == DEPOT_NAME {
                continue;
            }
            assert!(
                hull.least > 0.0,
                "goto_round_hulls_sandbox: the tender's envelope overlapped {}'s by {:.1} u",
                hull.name,
                -hull.least
            );
            info!(
                "goto_round_hulls_sandbox: PASS the leg kept {:.0} m of daylight to {}",
                Meters::from_engine(hull.least).get(),
                hull.name,
            );
        }
    }

    fn open_the_map(world: &mut World) {
        *world.resource_mut::<InterfacePaneType>() = InterfacePaneType::Map;
        world
            .resource_mut::<NextState<PauseStates>>()
            .set(PauseStates::Interface);
    }

    fn close_the_map(world: &mut World) {
        world
            .resource_mut::<NextState<PauseStates>>()
            .set(PauseStates::Unpaused);
    }

    fn set_theme(theme: &'static str) -> impl Fn(&mut World) {
        move |world: &mut World| {
            world.resource_mut::<SelectedUiTheme>().0 = theme.to_string();
        }
    }

    fn the_theme_is(theme: &'static str) -> Arc<Predicate> {
        when(move |world| world.resource::<ActiveUiTheme>().id() == theme)
    }

    /// Shoot the Map in both themes, then go back to phosphor.
    fn shoot_both(script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
        let mut script = script;
        for (theme, tag) in THEMES {
            let shot = format!("goto-round-hulls-map-{tag}.png");
            let written = shot.clone();
            script = script
                .step(format!("goto round hulls: switch to {tag}"))
                .on_enter(set_theme(theme))
                .until(the_theme_is(theme))
                .deadline(BEAT_SECS)
                .add()
                .step(format!("goto round hulls: settle {tag}"))
                .until(frames(SETTLE_FRAMES))
                .add()
                .step(format!("goto round hulls: shoot {shot}"))
                .on_enter(move |world: &mut World| shoot(world, &shot))
                .until(shot_written(written))
                .deadline(SHOT_DEADLINE_SECS)
                .add();
        }
        script
            .step("goto round hulls: back to phosphor")
            .on_enter(set_theme(PHOSPHOR_THEME_ID))
            .until(the_theme_is(PHOSPHOR_THEME_ID))
            .deadline(BEAT_SECS)
            .add()
    }

    /// The smoke walk. Inert unless `NOVA_AUTOPILOT` is set.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        let script = AutopilotPlugin::<GameStates>::new()
            .step("goto round hulls: load the void")
            .enter(GameStates::Loading)
            .until(when(staged))
            .deadline(LOAD_SECS)
            .add()
            .step("goto round hulls: lock the depot")
            .on_enter(|world: &mut World| {
                let (Some(player), Some(depot)) = (player(world), hull_root(world, DEPOT_ID))
                else {
                    panic!("goto_round_hulls_sandbox: the tender and the depot stand");
                };
                world.entity_mut(player).insert(TravelLock(Some(depot)));
            })
            .until(frames(LOCK_FRAMES))
            .add()
            .step("goto round hulls: press GOTO")
            .on_enter(press_action("autopilot_goto"))
            .until(frames(1))
            .add()
            .step("goto round hulls: release GOTO and wait for a held corner")
            .on_enter(release_action("autopilot_goto"))
            .until(when(corner_held))
            .deadline(BEAT_SECS)
            .add()
            .step("goto round hulls: open the Map")
            .on_enter(open_the_map)
            .until(when(the_map_shows))
            .deadline(BEAT_SECS)
            .add()
            .step("goto round hulls: wait for the line to bend")
            .until(when(the_line_bends))
            .deadline(BEAT_SECS)
            .add()
            .step("goto round hulls: check the bend")
            .on_enter(check_the_bend)
            .until(frames(SETTLE_FRAMES))
            .add();
        shoot_both(script)
            .step("goto round hulls: close the Map")
            .on_enter(close_the_map)
            .until(when(|world| !the_map_shows(world)))
            .deadline(BEAT_SECS)
            .add()
            .step("goto round hulls: fly the leg to the depot")
            .until(when(|world| {
                world
                    .get_resource::<Clearance>()
                    .is_some_and(|clearance| clearance.completed)
            }))
            .deadline(LEG_SECS)
            .add()
            .step("goto round hulls: check the daylight")
            .on_enter(check_the_daylight)
            .add()
    }
}
