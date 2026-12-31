//! surrender_sandbox: a raider with no docking port gives up its hold when it
//! is neutralized, and the player's intake takes the canisters in.
//!
//! The player flies the industrial start hull, spawned as New Game spawns a
//! start role. An Enemy raider stands 60 m off the intake door: a hull, a
//! flight computer and a PDC turret, no docking port, and 5 iron ore and 200
//! PDC rounds in its hold. Its engage range is 10 m, so it never closes or
//! fires on the player.
//!
//! What to try:
//!
//! 1. press `1`: the raider loses its gun and is neutralized, because it
//!    has no thruster;
//! 2. its hold and the gun's parts share leave in one canister off the
//!    top of its hull;
//! 3. the canister is in the intake's reach, so the intake's beam pulls it
//!    in. The raider's top faces away from the door, so the canister comes
//!    in straight through the raider: a pulled canister touches no hull,
//!    and the raider stays where it is;
//! 4. the raider keeps every other section: their parts wait on its hull
//!    until it is destroyed or stripped.
//!
//! ```text
//! nix develop --command cargo run --example surrender_sandbox --features debug
//! ```
//!
//! The diagnostics (`F3`) show the raider's state and hold, the canisters in
//! flight and the raider's items in the player's hold.
//!
//! Under `NOVA_AUTOPILOT=1` a smoke walk presses the same neutralize, waits
//! for the raider's hold to leave as a canister, shoots
//! `surrender-canister.png`, lets the beam pull for 5 s of game time and
//! shoots `surrender-crossing.png`, waits for the intake to take the ore and
//! the rounds, and shoots `surrender-taken.png`. It fails loudly if the
//! raider's velocity changed by more than 0.1 m/s from the canister's birth
//! to the take. Unset, no walk and no deadline run.

use bevy::prelude::*;
use clap::Parser;
use diagnostics::DiagnosticsPanel;
use nova_probe::fixtures::{self, prelude::*};
use nova_protocol::{nova_debug::diagnostics, prelude::*};

#[derive(Parser)]
#[command(name = "surrender_sandbox")]
#[command(version = "1.0.0")]
#[command(
    about = "A neutralized raider with no docking port jettisons its hold for the player's intake",
    long_about = None
)]
struct Cli;

/// Scenario id of the player ship.
const PLAYER_ID: &str = "surrender_player";
/// Scenario id of the raider.
const RAIDER_ID: &str = "surrender_raider";
/// The raider's PDC turret, the section `1` kills.
const RAIDER_GUN: &str = "surrender_guns";
/// The start role the player flies.
const PLAYER_ROLE: &str = "base/industrial";
/// How far out from the intake door the raider stands, in cells (10 m). Its
/// hold's canister is born about 25 m off its top, 85 m from the door, inside
/// the 120 m pull range. Its top faces straight away from the door, so the
/// pull's line from that canister to the door runs through the raider's hull.
const RAIDER_STANDOFF: f32 = 6.0;
/// The raider's hold: 5 iron ore and 200 PDC rounds, 90 kg of its one hull's
/// 100 kg.
const RAIDER_ORE: u32 = 5;
const RAIDER_ROUNDS: u32 = 200;

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new().with_game_plugins(sandbox_plugin).build();
    app.add_plugins(diagnostics::DiagnosticsHintPlugin::new(
        "press 1 to neutralize the raider; its hold floats out to your intake",
    ));

    if std::env::var_os("NOVA_AUTOPILOT").is_some() {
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

fn sandbox_plugin(app: &mut App) {
    app.add_systems(OnEnter(GameAssetsStates::Loaded), load_the_sandbox);
    app.add_systems(
        Update,
        (read_the_keys, draw_the_panel)
            .chain()
            .run_if(in_state(GameStates::Playing)),
    );
}

fn load_the_sandbox(world: &mut World) {
    let scenario = sandbox(world);
    world.trigger(LoadScenario::strict(scenario));
}

/// A start role's ship, as `SpawnStartRole` builds it, and where its intake
/// door faces: the door's cell and outward normal in the ship's frame.
///
/// # Panics
///
/// On a role or a hull the loaded content does not hold, or a hull with no
/// cargo intake.
fn role_ship(world: &World, role: &str) -> (String, SpaceshipConfig, Vec3, Vec3) {
    let role = world
        .resource::<GameStartRoles>()
        .get_role(&role.into())
        .unwrap_or_else(|| panic!("surrender_sandbox: no start role '{role}'"))
        .clone();
    let designs = world.resource::<GameShipDesigns>();
    let sections = world.resource::<GameSections>();
    let name = designs
        .get_design(&role.hull)
        .unwrap_or_else(|| panic!("surrender_sandbox: no hull '{}'", role.hull))
        .name
        .clone();
    let design = ShipDesignSource::prototype(role.hull.clone());
    let (hull, _) = resolve_ship_design(&design, designs, sections);
    let intake = hull
        .sections
        .iter()
        .find(|section| matches!(section.config.kind, SectionKind::CargoIntake(_)))
        .unwrap_or_else(|| panic!("surrender_sandbox: hull '{}' has no intake", role.hull));
    let (door, normal) = (intake.position, intake.rotation * Vec3::NEG_Z);
    let ship = SpaceshipConfig {
        section_damage: default(),
        look: ShipLook::styled(role.style.clone()),
        design,
        controller: SpaceshipController::Player(PlayerControllerConfig {
            input_mapping: start_role_bindings(&hull),
            docked_at: None,
        }),
        capabilities: default(),
        initial_spin_degrees: Vec3::ZERO,
        initial_velocity: MetersPerSecond3::ZERO,
        allegiance: None,
        inventory: role.kit.stock.clone(),
        lootable: false,
        credits: role.kit.credits,
    };
    (name, ship, door, normal)
}

/// The raider: a hull, a computer and the turret `1` kills, no thruster and
/// no docking port.
/// A ten-metre engage range keeps it parked and passive.
fn raider(world: &World) -> SpaceshipConfig {
    let items = world.resource::<GameItems>();
    SpaceshipConfig {
        allegiance: Some(Allegiance::Enemy),
        inventory: ShipInventoryStock::new([
            (
                items.design(&ItemDesignId::from("base/IronOre")).id.clone(),
                RAIDER_ORE,
            ),
            (
                items
                    .design(&ItemDesignId::from("base/PdcRound"))
                    .id
                    .clone(),
                RAIDER_ROUNDS,
            ),
        ]),
        ..fixtures::ship(
            world.resource::<GameSections>(),
            SpaceshipController::AI(AIControllerConfig {
                engage_range: Some(Meters(10.0)),
                ..default()
            }),
            &[
                SectionSpec::new("surrender_hull", "base/reinforced_hull_section", Vec3::ZERO),
                SectionSpec::new(
                    "surrender_computer",
                    "base/basic_controller_section",
                    Vec3::new(0.0, 0.0, 1.0),
                ),
                SectionSpec::new(
                    RAIDER_GUN,
                    "base/pdc_kinetic_turret_section",
                    Vec3::new(0.0, 0.75, 0.0),
                ),
            ],
        )
    }
}

fn object(
    id: &str,
    name: String,
    position: Meters3,
    rotation: Quat,
    ship: SpaceshipConfig,
) -> ScenarioObjectConfig {
    ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: id.to_string(),
            name,
            position,
            rotation,
        },
        kind: ScenarioObjectKind::Spaceship(ship),
    }
}

fn sandbox(world: &World) -> ScenarioConfig {
    let (player_name, player, door, normal) = role_ship(world, PLAYER_ROLE);
    let at = Meters3::from_engine(door + normal * RAIDER_STANDOFF);
    // Top away from the door, nose across the line to it.
    let (top, nose) = (normal, normal.any_orthonormal_vector());
    let facing = Quat::from_mat3(&Mat3::from_cols(top.cross(nose), top, nose));
    let objects = vec![
        object(
            PLAYER_ID,
            player_name,
            Meters3::ZERO,
            Quat::IDENTITY,
            player,
        ),
        object(RAIDER_ID, "Raider".to_string(), at, facing, raider(world)),
    ];
    ScenarioConfig {
        description: "A raider with no docking port off the player's intake".to_string(),
        events: fixtures::spawn_on_start(
            [
                objects,
                ThreePointRig::around("surrender", Meters3::ZERO, 20.0).objects(),
            ]
            .concat(),
        ),
        ..ScenarioConfig::new(
            "surrender_sandbox".to_string(),
            "Surrender Sandbox".to_string(),
            world.resource::<GameAssets>().cubemap.clone().into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    }
}

/// The ship root carrying scenario id `id`.
fn ship_by_id(world: &World, id: &str) -> Option<Entity> {
    world
        .try_query_filtered::<(Entity, &EntityId), With<SpaceshipRootMarker>>()
        .and_then(|mut query| {
            query
                .iter(world)
                .find(|(_, live)| live.0 == id)
                .map(|(entity, _)| entity)
        })
}

/// Kill the raider's gun: a ship with no working weapon and no thruster is
/// neutralized.
fn neutralize_the_raider(world: &mut World) {
    let gun = world
        .query_filtered::<(Entity, &EntityId), With<SectionMarker>>()
        .iter(world)
        .find(|(_, live)| live.0 == RAIDER_GUN)
        .map(|(entity, _)| entity);
    let Some(gun) = gun else {
        return;
    };
    world.trigger(HealthApplyDamage {
        entity: gun,
        source: None,
        amount: 1e6,
    });
    info!("surrender sandbox: the raider's gun is gone");
}

/// `1` neutralizes the raider.
fn read_the_keys(world: &mut World) {
    if world
        .resource::<ButtonInput<KeyCode>>()
        .just_pressed(KeyCode::Digit1)
    {
        neutralize_the_raider(world);
    }
}

/// How many of the raider's ore and rounds `ship` holds.
fn raider_items(world: &World, ship: Option<Entity>) -> (u32, u32) {
    let items = world.resource::<GameItems>();
    let ore = items.design(&ItemDesignId::from("base/IronOre")).id.clone();
    let rounds = items
        .design(&ItemDesignId::from("base/PdcRound"))
        .id
        .clone();
    ship.and_then(|ship| world.get::<ShipInventory>(ship))
        .map_or((0, 0), |hold| (hold.count(&ore), hold.count(&rounds)))
}

/// The panel: the raider's state and hold, the canisters in flight and the
/// player's ore and rounds.
fn draw_the_panel(world: &mut World) {
    let raider = ship_by_id(world, RAIDER_ID);
    let player = ship_by_id(world, PLAYER_ID);
    let neutralized = raider.is_some_and(|raider| world.get::<NeutralizedMarker>(raider).is_some());
    let (raider_ore, raider_rounds) = raider_items(world, raider);
    let (player_ore, player_rounds) = raider_items(world, player);
    let canisters = world
        .query_filtered::<(), With<CargoCanister>>()
        .iter(world)
        .count();
    let mut panel = world.resource_mut::<DiagnosticsPanel>();
    panel.hint("1", "neutralize the raider");
    panel.line(format!(
        "raider: {}, hold {raider_ore} ore {raider_rounds} rounds",
        if neutralized { "neutralized" } else { "live" }
    ));
    panel.line(format!("canisters in flight: {canisters}"));
    panel.line(format!(
        "your hold: {player_ore} ore {player_rounds} rounds"
    ));
}

mod smoke {
    use std::sync::Arc;

    use avian3d::prelude::LinearVelocity;
    use bevy::prelude::*;
    use nova_protocol::{
        nova_debug::harness::{shoot, AutopilotPlugin, Predicate},
        prelude::*,
    };

    use super::{
        neutralize_the_raider, raider_items, ship_by_id, PLAYER_ID, RAIDER_ID, RAIDER_ORE,
        RAIDER_ROUNDS,
    };

    /// Real seconds the load may take on lavapipe.
    const LOAD_DEADLINE: f32 = 600.0;
    /// Real seconds a beat or a shot may take on lavapipe.
    const BEAT_DEADLINE: f32 = 300.0;
    /// Frames the scene gets to settle before a shot.
    const SETTLE_FRAMES: u32 = 6;
    /// Game seconds the beam pulls before the crossing shot: up to speed in
    /// 2 s, then into the raider's hull at 8 m/s.
    const CROSSING_SECS: f32 = 5.0;
    /// The most the raider's velocity may change while the beam pulls its
    /// hold through it, in m/s. A shove was the beam's 8 m/s.
    const RAIDER_SHOVE_BOUND: f32 = 0.1;

    /// The player's ore and rounds when the walk pressed `1`.
    #[derive(Resource, Clone, Copy)]
    struct Before((u32, u32));

    /// The raider's velocity and the game clock when its hold's canister was
    /// born.
    #[derive(Resource, Clone, Copy)]
    struct AtBirth {
        raider_velocity: Vec3,
        elapsed: f32,
    }

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    fn cast_staged(world: &World) -> bool {
        ship_by_id(world, PLAYER_ID).is_some() && ship_by_id(world, RAIDER_ID).is_some()
    }

    /// The raider is neutralized, its hold is empty, and a canister carries
    /// its ore and rounds.
    fn hold_surrendered(world: &World) -> bool {
        let Some(raider) = ship_by_id(world, RAIDER_ID) else {
            return false;
        };
        if world.get::<NeutralizedMarker>(raider).is_none()
            || raider_items(world, Some(raider)) != (0, 0)
        {
            return false;
        }
        let items = world.resource::<GameItems>();
        let ore = items.design(&ItemDesignId::from("base/IronOre")).id.clone();
        let rounds = items
            .design(&ItemDesignId::from("base/PdcRound"))
            .id
            .clone();
        world
            .try_query::<&CargoCanister>()
            .is_some_and(|mut query| {
                query.iter(world).any(|canister| {
                    canister
                        .stacks()
                        .any(|(item, count)| *item == ore && count == RAIDER_ORE)
                        && canister
                            .stacks()
                            .any(|(item, count)| *item == rounds && count == RAIDER_ROUNDS)
                })
            })
    }

    /// The player's hold gained the raider's ore and rounds.
    fn hold_taken(world: &World) -> bool {
        let Before((ore, rounds)) = *world.resource::<Before>();
        let player = ship_by_id(world, PLAYER_ID);
        let (now_ore, now_rounds) = raider_items(world, player);
        now_ore >= ore + RAIDER_ORE && now_rounds >= rounds + RAIDER_ROUNDS
    }

    fn press_one(world: &mut World) {
        let player = ship_by_id(world, PLAYER_ID);
        let before = raider_items(world, player);
        world.insert_resource(Before(before));
        neutralize_the_raider(world);
    }

    /// The raider's velocity now.
    fn raider_velocity(world: &World) -> Vec3 {
        let raider = ship_by_id(world, RAIDER_ID).expect("the raider stays in the world");
        world
            .get::<LinearVelocity>(raider)
            .expect("the raider is a body")
            .0
    }

    /// The beam has pulled for [`CROSSING_SECS`] of game time.
    fn crossing_reached(world: &World) -> bool {
        let AtBirth { elapsed, .. } = *world.resource::<AtBirth>();
        world.resource::<Time<Virtual>>().elapsed_secs() - elapsed >= CROSSING_SECS
    }

    fn report_the_surrender(world: &mut World) {
        world.insert_resource(AtBirth {
            raider_velocity: raider_velocity(world),
            elapsed: world.resource::<Time<Virtual>>().elapsed_secs(),
        });
        let raider = ship_by_id(world, RAIDER_ID).expect("the raider stays in the world");
        let sections = world.get::<Children>(raider).map_or(0, |children| {
            children
                .iter()
                .filter(|child| world.get::<SectionMarker>(*child).is_some())
                .count()
        });
        assert!(
            sections >= 2,
            "surrender_sandbox: the hull keeps its sections"
        );
        nova_probe::probe_marker(
            world,
            "outcome: a neutralized raider with no dock jettisons its hold",
            serde_json::json!({ "ore": RAIDER_ORE, "rounds": RAIDER_ROUNDS, "sections": sections }),
        );
        info!(
            "surrender sandbox: PASS the raider's hold left in a canister, {sections} sections stay"
        );
    }

    fn report_the_take(world: &mut World) {
        let player = ship_by_id(world, PLAYER_ID);
        let (ore, rounds) = raider_items(world, player);
        let AtBirth {
            raider_velocity: before,
            ..
        } = *world.resource::<AtBirth>();
        let shove = MetersPerSecond3::from_engine(raider_velocity(world) - before)
            .0
            .length();
        nova_probe::probe_marker(
            world,
            "outcome: the intake takes the jettisoned hold",
            serde_json::json!({ "ore": ore, "rounds": rounds, "raider_shove_mps": shove }),
        );
        assert!(
            shove <= RAIDER_SHOVE_BOUND,
            "surrender_sandbox: the pulled canister shoved the raider by {shove} m/s"
        );
        info!(
            "surrender sandbox: PASS the intake took the hold: {ore} ore, {rounds} rounds; \
             the raider's velocity changed by {shove:.4} m/s"
        );
    }

    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        AutopilotPlugin::<GameStates>::new()
            .step("surrender sandbox: load the cast")
            .enter(GameStates::Loading)
            .until(and(
                and(state_is(GameStates::Playing), player_ship_present()),
                when(cast_staged),
            ))
            .deadline(LOAD_DEADLINE)
            .add()
            .step("surrender sandbox: settle")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("surrender sandbox: neutralize the raider")
            .on_enter(press_one)
            .until(when(hold_surrendered))
            .deadline(BEAT_DEADLINE)
            .add()
            .step("surrender sandbox: report the surrender")
            .on_enter(report_the_surrender)
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("surrender sandbox: shoot the canister")
            .on_enter(|world: &mut World| shoot(world, "surrender-canister.png"))
            .until(shot_written("surrender-canister.png".to_string()))
            .deadline(BEAT_DEADLINE)
            .add()
            .step("surrender sandbox: the beam pulls through the raider")
            .until(when(crossing_reached))
            .deadline(BEAT_DEADLINE)
            .add()
            .step("surrender sandbox: shoot the crossing")
            .on_enter(|world: &mut World| shoot(world, "surrender-crossing.png"))
            .until(shot_written("surrender-crossing.png".to_string()))
            .deadline(BEAT_DEADLINE)
            .add()
            .step("surrender sandbox: the intake takes the hold")
            .until(when(hold_taken))
            .deadline(BEAT_DEADLINE)
            .add()
            .step("surrender sandbox: report the take")
            .on_enter(report_the_take)
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("surrender sandbox: shoot the take")
            .on_enter(|world: &mut World| shoot(world, "surrender-taken.png"))
            .until(shot_written("surrender-taken.png".to_string()))
            .deadline(BEAT_DEADLINE)
            .add()
    }
}
