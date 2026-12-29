//! mine_and_sell: cut ore out of a rock, take one of its canisters aboard and
//! sell exactly that canister's ore to a docked trader.
//!
//! `screenshot_mining_beam` proves the beam and the canisters, `trade_loop`
//! proves the Inventory pane's trades, and the intake's ECS examples prove the
//! take. None of them proves that the ore a pulse cuts is the ore a player
//! sells. This example runs the three in one session on their production
//! paths: the real `mine` key on the shipped mining tug's bow emitter, a
//! canister the rock drops emptied into the empty hold through its dorsal
//! cargo intake, the real `dock` key on a trader's port, and Sell through the
//! pane.
//!
//! The trader is a live spar that is not lootable and holds credits. It
//! exists only in this example: no shipped scenario carries it.
//!
//! What to do:
//!
//! 1. face the rock and hold the mine key (`V`) until ore pays, then let it
//!    up.
//! 2. fly the dorsal intake under the canisters the rock drops: each one
//!    within 120 m in front of the door shows its tag and a pickup line, and
//!    the intake pulls it in while the door opens.
//! 3. fly the port collar onto the trader's port, lock the trader and
//!    press the dock key.
//! 4. press TAB, pick Inventory, click Stone ore on your side, pick Sell and
//!    Max, and Confirm.
//!
//! ```text
//! cargo run --example mine_and_sell --features debug
//! ```
//!
//! Under `NOVA_AUTOPILOT=1` the script plays all four steps. It keys the beam
//! until at least five ore is cut, which drops more than one canister, and
//! tracks the one holding the most ore. It flies the tug with the flight
//! computer's `MatchVelocity`, the primitive every AI pilot steers with: down
//! clear of the canisters toward a point under the tracked one. Once the
//! intake's door is fully open it holds still while the intake pulls in the
//! canister and every other canister in reach. It waits for the door to shut,
//! then holds the berth beside the trader and docks with the real key. A
//! canister out of the pull stays in space, so the ore sold is the ore
//! collected, not the ore mined. It fails loudly if the rock's lost corners,
//! the pulse log and the ore in canisters, the queue and the hold disagree,
//! if a canister leaves without a take, if the tracked canister is not taken,
//! if the hold gains other than exactly the taken ore and its mass, or if the
//! Sell does not move exactly that ore and its bid between the two ships. It
//! logs each canister's birth and take on the game clock. `NOVA_CAPTURE=1`
//! also writes the mining, the pickup, the take and the Sell frames, and
//! records the pull through the take as the site's
//! `loop-section-cargo-intake` webm.
//!
//! The walk is long on lavapipe: set `NOVA_AUTOPILOT_DEADLINE` past the
//! default backstop.

#[path = "../screenshots/shared/kit.rs"]
mod kit;

use bevy::prelude::*;
use clap::Parser;
use docking_pair::spar;
use nova_input::prelude::InputSource;
use nova_protocol::prelude::*;

#[path = "shared/docking_pair.rs"]
#[expect(
    dead_code,
    reason = "this example docks with the spar alone; the tender is the other examples' hull"
)]
mod docking_pair;

#[derive(Parser)]
#[command(name = "mine_and_sell")]
#[command(version = "1.0.0")]
#[command(about = "Mine ore, take its canister aboard and sell it to a docked trader", long_about = None)]
struct Cli;

/// Scenario id of the tug the player flies.
const PLAYER_ID: &str = "miner";
/// The tug's name.
const PLAYER_NAME: &str = "Miner";
/// Scenario id of the ore rock.
const ROCK_ID: &str = "ore_rock";
/// Scenario id of the trader.
const TRADER_ID: &str = "trader";
/// The trader's name, which the pane's note line reads.
const TRADER_NAME: &str = "Trader";

/// The rock of `screenshot_mining_beam`: dead ahead of the mining tug's
/// bow emitter, its near face about 58 m out, clear of the bow.
const ROCK_CENTRE: Vec3 = Vec3::new(0.0, 0.0, -22.5);
const ROCK_RADIUS: Meters = Meters(25.0);
const ROCK_SEED: u32 = 7;

/// Where the tug's root rests to dock, in engine units: aft of the rock
/// and below the line the canister drifts along, so no canister crosses the
/// berth.
const BERTH: Vec3 = Vec3::new(0.0, -5.0, 12.0);

/// Where the trader stands, in engine units: to port of the berth, level with
/// the tug's port collar at cell (-2, 0, -1), turned so its port faces that
/// collar. The collar face stands 25 m off the tug's centreline and the port
/// face 25 m off the spar's root, which leaves a 5 m face gap, half the
/// capture distance.
const TRADER_POSITION: Vec3 = Vec3::new(BERTH.x - 5.5, BERTH.y, BERTH.z - 1.0);

/// What the tug holds at spawn: an empty hold and a few credits.
const PLAYER_CREDITS: u32 = 50;
/// What the trader carries at spawn: no ore, so every ore it ends with is
/// the ore it bought.
const TRADER_STOCK: &[(&str, u32)] = &[("base/Rations", 10)];
/// The trader's credits at spawn: enough for any one pulse's ore.
const TRADER_CREDITS: u32 = 1_000;

/// Every [`MiningPulse`] outcome in order.
#[derive(Resource, Default)]
struct PulseLog(Vec<Result<u32, MiningRefusalType>>);

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new()
        .with_game_plugins(mine_and_sell_plugin)
        .build();

    #[cfg(feature = "debug")]
    walk::add(&mut app);

    app.run()
}

fn mine_and_sell_plugin(app: &mut App) {
    app.init_resource::<PulseLog>();
    app.add_observer(|pulse: On<MiningPulse>, mut log: ResMut<PulseLog>| {
        log.0.push(pulse.outcome);
    });
    app.add_systems(OnEnter(GameAssetsStates::Loaded), load_scene);
    // A void scene has no session, so the loader gives it no rules and a cut
    // rock would pay no ore. This one takes the rules of the open world.
    app.add_systems(
        Update,
        (|nova: Res<GameNovaWorld>, mut rules: ResMut<ActiveEngineRules>| {
            *rules = nova.rules_for("", true);
        })
        .run_if(resource_exists::<GameNovaWorld>.and_then(resource_added::<ActiveEngineRules>)),
    );
}

fn ship_object(
    id: &str,
    name: &str,
    position: Vec3,
    rotation: Quat,
    ship: SpaceshipConfig,
) -> EventActionConfig {
    EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: id.to_string(),
            name: name.to_string(),
            position: Meters3::from_engine(position),
            rotation,
        },
        kind: ScenarioObjectKind::Spaceship(ship),
    })
}

fn load_scene(mut commands: Commands, game_assets: Res<GameAssets>, ships: Res<GameShipDesigns>) {
    let player = ship_object(
        PLAYER_ID,
        PLAYER_NAME,
        Vec3::ZERO,
        Quat::IDENTITY,
        SpaceshipConfig {
            controller: SpaceshipController::Player(PlayerControllerConfig {
                input_mapping: [(
                    "mining_beam".to_string(),
                    vec![InputSource::Keyboard(KeyCode::KeyV)],
                )]
                .into(),
                docked_at: None,
            }),
            design: ShipDesignSource::Inline(kit::catalog_ship(&ships, "base/mining_tug")),
            inventory: ShipInventoryStock::new([]),
            credits: PLAYER_CREDITS,
            ..default()
        },
    );
    // Live and not lootable: a docked ship the pane trades with rather than
    // takes from. Its credits pay for the Sell.
    let trader = ship_object(
        TRADER_ID,
        TRADER_NAME,
        TRADER_POSITION,
        Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2),
        SpaceshipConfig {
            controller: SpaceshipController::None,
            look: ShipLook::styled("base/industrial"),
            design: ShipDesignSource::Inline(spar()),
            allegiance: Some(Allegiance::Neutral),
            inventory: ShipInventoryStock::new(
                TRADER_STOCK.iter().map(|&(id, count)| (id.into(), count)),
            ),
            lootable: false,
            credits: TRADER_CREDITS,
            ..default()
        },
    );
    let rock = EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: ROCK_ID.to_string(),
            name: "Ore Rock".to_string(),
            position: Meters3::from_engine(ROCK_CENTRE),
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Asteroid(AsteroidConfig {
            design: "base/rock".into(),
            radius: ROCK_RADIUS,
            texture: game_assets.asteroid_texture.clone().into(),
            kind: KIND_ROCK.into(),
            destroy_sound: None,
            initial_velocity: MetersPerSecond3::ZERO,
            lock_signature: None,
            seed: Some(ROCK_SEED),
        }),
    });
    commands.trigger(LoadScenario::strict(ScenarioConfig {
        description: "Mine a rock, take the ore aboard and sell it to a docked trader".to_string(),
        events: vec![ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnStart,
            once: None,
            filters: vec![],
            actions: [
                vec![player, rock, trader],
                ThreePointRig::around("mine", Meters3::from_engine(Vec3::new(0.0, -2.0, 0.0)), 8.0)
                    .actions(),
            ]
            .concat(),
        }],
        ..ScenarioConfig::new(
            "mine_and_sell".to_string(),
            "Mine and Sell".to_string(),
            game_assets.cubemap.clone().into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    }));
}

/// The harnessed walk and the flight computer it flies the pickup and the
/// berth with.
#[cfg(feature = "debug")]
mod walk {
    use std::{collections::BTreeMap, sync::Arc};

    use avian3d::prelude::LinearVelocity;
    use nova_input::prelude::{dispatch, InputPhase};
    use nova_protocol::{
        nova_debug::harness::{hide_status_bar, AutopilotPlugin, LoopCapturePlugin, Predicate},
        nova_interface::pane::InterfacePaneType,
    };

    use super::*;

    /// The mining tug's emitter face centre, in engine units from its root:
    /// the -Z face of its cell at (0, 0, -6).
    const EMITTER_FACE: Vec3 = Vec3::new(0.0, 0.0, -6.5);

    /// The rock's near face on the beam line, as meshed from its seed.
    const ROCK_NEAR_FACE: Vec3 = Vec3::new(0.0, 0.0, -12.3);

    /// The ore the rock's kind yields.
    const ORE: &str = "base/StoneOre";

    /// Real-seconds backstop for a state wait, long enough for lavapipe
    /// frames.
    const STEP_DEADLINE: f32 = 120.0;
    /// Real-seconds backstop for a flown leg: the tug flies under the
    /// canister at a few m/s.
    const FLIGHT_DEADLINE: f32 = 900.0;

    /// The least z the tug's root is flown to, in engine units, so its
    /// bow keeps clear of the rock while it waits under the canister.
    const SAFE_Z: f32 = 0.0;
    /// How far below the canister the helm aims the intake face, in engine
    /// units: inside the pull range and clear of the bridge and the turrets.
    const HOVER_CLEARANCE: f32 = 2.5;
    /// Velocity per engine unit of position error, per second.
    const GAIN: f32 = 0.8;
    /// The largest correction the helm asks for, in engine units per second:
    /// small enough for the RCS to trim with the nose held.
    const MAX_CORRECTION: f32 = 0.4;
    /// How near a held point the tug must rest, in engine units and
    /// engine units per second.
    const HOLD_ARRIVAL: f32 = 0.08;
    const HOLD_REST: f32 = 0.03;
    /// Ore to cut before the mine key comes up: more than one, so a count of
    /// canisters or of pulses cannot pass for a count of ore.
    const MINED_ORE_FLOOR: u32 = 5;
    /// Where the tug closes on the berth from: beside it, clear of the
    /// spar, so the last leg is straight across the gap.
    const BERTH_APPROACH: Vec3 = Vec3::new(BERTH.x + 2.0, BERTH.y, BERTH.z);

    /// The frames the capture path writes.
    const MINING_SHOT: &str = "mine-sell-mining.png";
    const PICKUP_SHOT: &str = "wiki-section-cargo-intake.png";
    const TAKEN_SHOT: &str = "mine-sell-taken.png";
    const SOLD_SHOT: &str = "mine-sell-sold.png";
    /// The site's intake loop: from the pickup shot through the take.
    const INTAKE_LOOP: &str = "loop-section-cargo-intake";
    /// Game seconds the loop holds after the take.
    const INTAKE_LOOP_TAIL_SECS: f32 = 1.0;

    /// What the flight computer is asked to do.
    #[derive(Resource, Default, Clone, Copy, PartialEq)]
    enum Helm {
        /// Nothing: the script owns the ship.
        #[default]
        Off,
        /// Fly the intake face toward a point under `canister`; hold still
        /// once the door is fully open, while it pulls the canister in.
        Track { canister: Entity },
        /// Come to rest with the root at a world point.
        Hold(Vec3),
    }

    /// What the walk records to compare later.
    #[derive(Resource, Default)]
    struct FlowProof {
        /// The rock's solid corners when its field first exists.
        seeded_corners: Option<u32>,
        /// Every canister seen, with the ore it held.
        canisters: BTreeMap<Entity, u32>,
        /// Game seconds (`Time<Virtual>`) at which each canister was first
        /// seen and, once it left the world through a take, when it left.
        stamps: BTreeMap<Entity, (f64, Option<f64>)>,
        /// [`CargoCanisterTaken`] events.
        taken: u32,
        /// The canister the helm tracks: the one holding the most ore once
        /// the rock has dropped them all.
        target: Option<Entity>,
        /// The ore the hold took, once the take is checked.
        collected: Option<u32>,
    }

    pub(super) fn add(app: &mut App) {
        app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
        app.add_plugins(LoopCapturePlugin::default());
        app.add_systems(Startup, (force_capture_resolution, hide_dev_overlays));
        app.init_resource::<Helm>();
        app.init_resource::<FlowProof>();
        app.add_observer(|_: On<CargoCanisterTaken>, mut proof: ResMut<FlowProof>| {
            proof.taken += 1;
        });
        app.add_systems(Update, steer_helm);
        // `Last`: after every canister spawn and take this frame.
        app.add_systems(Last, record_proof);
        app.add_plugins(script());
    }

    /// Fly [`Helm`] with the flight computer's `MatchVelocity`, the nose held
    /// forward.
    fn steer_helm(
        mut commands: Commands,
        helm: Res<Helm>,
        mut q_player: Query<
            (Entity, &GlobalTransform, Option<&mut Autopilot>),
            With<PlayerSpaceshipMarker>,
        >,
        q_intakes: Query<
            (
                &ChildOf,
                &GlobalTransform,
                &SectionCollider,
                &SectionAnimations,
            ),
            With<CargoIntakeSectionMarker>,
        >,
        q_canisters: Query<(&GlobalTransform, &LinearVelocity), With<CargoCanister>>,
    ) {
        if *helm == Helm::Off {
            return;
        }
        let Ok((ship, ship_pose, autopilot)) = q_player.single_mut() else {
            return;
        };
        let at = ship_pose.translation();
        let velocity = match *helm {
            Helm::Off => return,
            Helm::Hold(point) => ((point - at) * GAIN).clamp_length_max(MAX_CORRECTION),
            Helm::Track { canister } => {
                let Some((_, intake, collider, animations)) = q_intakes
                    .iter()
                    .find(|(&ChildOf(parent), ..)| parent == ship)
                else {
                    panic!("mine_and_sell: the tug has no cargo intake");
                };
                let open = animations
                    .cue_progress(SectionAnimationCue::IntakeDoor)
                    .is_some_and(|progress| progress >= 1.0);
                let (face, normal) =
                    cargo_intake_face(intake.translation(), intake.rotation(), *collider);
                match q_canisters.get(canister) {
                    // Taken or gone, or the door pulls it: hold still.
                    Err(_) => Vec3::ZERO,
                    Ok(_) if open => Vec3::ZERO,
                    Ok((canister_pose, canister_velocity)) => {
                        let centre = canister_pose.translation();
                        let mut goal = at + (centre - normal * HOVER_CLEARANCE - face);
                        let held_back = goal.z < SAFE_Z;
                        goal.z = goal.z.max(SAFE_Z);
                        let mut feed = canister_velocity.0;
                        if held_back {
                            feed.z = 0.0;
                        }
                        feed + ((goal - at) * GAIN).clamp_length_max(MAX_CORRECTION)
                    }
                }
            }
        };
        let action = AutopilotAction::MatchVelocity {
            velocity,
            facing: Some(Dir3::NEG_Z),
            rcs: true,
        };
        match autopilot {
            Some(mut autopilot) => {
                if autopilot.action != action {
                    autopilot.action = action;
                }
            }
            None => {
                commands.entity(ship).insert(Autopilot::engage(action));
            }
        }
    }

    /// Record the rock's solid corners when its field first exists, and every
    /// canister's ore.
    fn record_proof(world: &mut World) {
        let items = world.resource::<GameItems>().clone();
        let now = world.resource::<Time<Virtual>>().elapsed_secs_f64();
        let seen: Vec<(Entity, u32, u64)> = world
            .query::<(Entity, &CargoCanister)>()
            .iter(world)
            .map(|(entity, canister)| (entity, ore_in(canister), canister.total_mass_g(&items)))
            .collect();
        for (entity, ore, mass) in seen {
            assert_eq!(
                mass,
                u64::from(ore * items.design(&ORE.into()).mass_g),
                "mine_and_sell: a canister's mass is not its ore's"
            );
            let mut proof = world.resource_mut::<FlowProof>();
            match proof.canisters.insert(entity, ore) {
                None => {
                    proof.stamps.insert(entity, (now, None));
                    info!("mine_and_sell: canister {entity:?} holds {ore} ore, born t={now:.2}s");
                }
                Some(recorded) => {
                    assert_eq!(recorded, ore, "mine_and_sell: a canister's ore changed");
                }
            }
        }
        let mut live = world.query_filtered::<Entity, With<CargoCanister>>();
        let live: Vec<Entity> = live.iter(world).collect();
        let mut proof = world.resource_mut::<FlowProof>();
        for (entity, (born, gone)) in &mut proof.stamps {
            if gone.is_none() && !live.contains(entity) {
                *gone = Some(now);
                info!(
                    "mine_and_sell: canister {entity:?} left at t={now:.2}s, {:.2}s after its birth",
                    now - *born
                );
            }
        }
        if proof.seeded_corners.is_some() {
            return;
        }
        if let Some((corners, _)) = solid_corners(world) {
            info!("mine_and_sell: seeded field holds {corners} solid corner(s)");
            world.resource_mut::<FlowProof>().seeded_corners = Some(corners);
        }
    }

    /// The ore one canister holds.
    fn ore_in(canister: &CargoCanister) -> u32 {
        canister
            .stacks()
            .filter(|(item, _)| item.as_str() == ORE)
            .map(|(_, count)| count)
            .sum()
    }

    /// The rock's solid corners before any cut and now, once its field exists.
    fn solid_corners(world: &mut World) -> Option<(u32, u32)> {
        let mut fields = world.query::<&AsteroidField>();
        let field = fields.iter(world).next()?;
        let [before, now] = [field.pristine(), field.solid()]
            .map(|solid| (solid.solid_volume() / solid.cell_size().powi(3)).round() as u32);
        Some((before, now))
    }

    /// Corners the pulse log says were flipped.
    fn logged_corners(world: &World) -> u32 {
        world
            .resource::<PulseLog>()
            .0
            .iter()
            .filter_map(|outcome| outcome.ok())
            .sum()
    }

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    fn world_has<T: Component>(world: &World) -> bool {
        world
            .try_query_filtered::<(), With<T>>()
            .is_some_and(|mut query| query.iter(world).next().is_some())
    }

    fn set_paused(world: &mut World, paused: bool) {
        let mut time = world.resource_mut::<Time<Virtual>>();
        if paused {
            time.pause();
        } else {
            time.unpause();
        }
    }

    fn root(world: &mut World, id: &str) -> Entity {
        kit::ship_root(world, id).unwrap_or_else(|| panic!("mine_and_sell: no ship {id}"))
    }

    fn inventory(world: &mut World, id: &str) -> ShipInventory {
        let ship = root(world, id);
        world
            .get::<ShipInventory>(ship)
            .unwrap_or_else(|| panic!("mine_and_sell: {id} has no ShipInventory"))
            .clone()
    }

    fn credits(world: &mut World, id: &str) -> u32 {
        let ship = root(world, id);
        world
            .get::<ShipCredits>(ship)
            .unwrap_or_else(|| panic!("mine_and_sell: {id} has no ShipCredits"))
            .0
    }

    /// Check the ore ledger and return the ore picked up.
    ///
    /// Every corner the pulses flipped left the rock's field, and is one ore
    /// in a live canister, in the rock's queue, or in a canister an intake
    /// took. Every canister that left the world left through a take, and
    /// the ore taken is the ore both holds carry: nothing made, lost or
    /// counted twice.
    fn check_ledger(world: &mut World, stage: &str) -> u32 {
        assert!(
            !world_has::<MinedOre>(world),
            "mine_and_sell {stage}: ore is still owed"
        );
        let flipped = logged_corners(world);
        let seeded = world
            .resource::<FlowProof>()
            .seeded_corners
            .expect("the seeded field was counted");
        let (_, left) = solid_corners(world).expect("the rock keeps its field");
        assert_eq!(
            seeded - left,
            flipped,
            "mine_and_sell {stage}: the field lost what the pulses flipped"
        );
        let live: BTreeMap<Entity, u32> = world
            .query::<(Entity, &CargoCanister)>()
            .iter(world)
            .map(|(entity, canister)| (entity, ore_in(canister)))
            .collect();
        let queued: u32 = world
            .query::<&MinedCanisterQueue>()
            .iter(world)
            .flat_map(MinedCanisterQueue::canisters)
            .map(ore_in)
            .sum();
        let proof = world.resource::<FlowProof>();
        let gone: Vec<u32> = proof
            .canisters
            .iter()
            .filter(|(entity, _)| !live.contains_key(entity))
            .map(|(_, ore)| *ore)
            .collect();
        let taken = proof.taken;
        let spawned: u32 = live.values().sum();
        let picked: u32 = gone.iter().sum();
        let ore_id = ORE.into();
        let held =
            inventory(world, PLAYER_ID).count(&ore_id) + inventory(world, TRADER_ID).count(&ore_id);
        info!(
            "mine_and_sell {stage}: {flipped} ore mined = {spawned} in {} live canister(s) \
             + {queued} queued + {picked} picked up in {} canister(s); holds carry {held}",
            live.len(),
            gone.len()
        );
        assert_eq!(
            gone.len(),
            taken as usize,
            "mine_and_sell {stage}: a canister left the world without a take"
        );
        assert_eq!(
            spawned + queued + picked,
            flipped,
            "mine_and_sell {stage}: mined ore is not spawned + queued + picked up"
        );
        assert_eq!(
            held, picked,
            "mine_and_sell {stage}: the holds carry other ore than the intake took"
        );
        picked
    }

    /// The step after the take: the tracked canister is gone through a
    /// take, with any other canister the pull brought in, and the hold gained
    /// exactly the taken ore and its mass.
    fn check_take(world: &mut World) {
        let proof = world.resource::<FlowProof>();
        let target = proof.target.expect("a canister was tracked");
        let target_ore = proof.canisters[&target];
        assert!(
            world.get_entity(target).is_err(),
            "mine_and_sell: the tracked canister is still in the world"
        );
        let taken = proof.taken;
        let picked = check_ledger(world, "after the take");
        assert!(
            picked >= target_ore,
            "the intake took the tracked canister's {target_ore} ore, the hold has {picked}"
        );
        info!("mine_and_sell: the pull brought in {taken} canister(s), {picked} ore");
        let items = world.resource::<GameItems>().clone();
        let ore_id = ORE.into();
        let hold = inventory(world, PLAYER_ID);
        assert_eq!(
            hold.count(&ore_id),
            picked,
            "the hold holds the picked-up ore"
        );
        assert_eq!(
            hold.used_g(&items),
            u64::from(picked * items.design(&ore_id).mass_g),
            "the hold's mass is the picked-up ore's"
        );
        assert_eq!(credits(world, PLAYER_ID), PLAYER_CREDITS);
        world.resource_mut::<FlowProof>().collected = Some(picked);
    }

    /// The step after the Sell: exactly the collected ore moved at its bid,
    /// and nothing else changed.
    fn check_sell(world: &mut World) {
        let collected = world
            .resource::<FlowProof>()
            .collected
            .expect("the take was checked");
        assert_eq!(check_ledger(world, "after the Sell"), collected);
        let items = world.resource::<GameItems>().clone();
        let ore_id = ORE.into();
        let price = u32::try_from(items.design(&ore_id).reference_price().sell_cr(collected))
            .expect("mine_and_sell: the sale fits a u32 balance");
        let own = inventory(world, PLAYER_ID);
        let partner = inventory(world, TRADER_ID);
        assert!(own.is_empty(), "the tug's hold is empty after the Sell");
        let mut expected: Vec<(&str, u32)> = TRADER_STOCK.to_vec();
        expected.push((ORE, collected));
        expected.sort_by_key(|(item, _)| *item);
        let mut stacks: Vec<(&str, u32)> = partner
            .stacks()
            .map(|(id, count)| (id.as_str(), count))
            .collect();
        stacks.sort_by_key(|(item, _)| *item);
        assert_eq!(stacks, expected, "the trader holds its stock and the ore");
        let own_credits = credits(world, PLAYER_ID);
        let partner_credits = credits(world, TRADER_ID);
        let now = world.resource::<Time<Virtual>>().elapsed_secs_f64();
        info!(
            "mine_and_sell: sold {collected} ore for {price} cr at t={now:.2}s: tug \
             {own_credits} cr, trader {partner_credits} cr"
        );
        assert_eq!(own_credits, PLAYER_CREDITS + price);
        assert_eq!(partner_credits, TRADER_CREDITS - price);
    }

    /// Advance once the tug's hold is empty: the Sell moved the ore. The pane
    /// shows no sale sentence, so the walk judges the ledger, and `check_sell`
    /// then proves the counts and the credits.
    fn the_sale_landed() -> Arc<Predicate> {
        when(|world| {
            world
                .try_query_filtered::<(&EntityId, &ShipInventory), With<SpaceshipRootMarker>>()
                .is_some_and(|mut ships| {
                    ships
                        .iter(world)
                        .any(|(id, hold)| id.0 == PLAYER_ID && hold.is_empty())
                })
        })
    }

    fn the_interface_shows(pane: InterfacePaneType) -> Arc<Predicate> {
        when(move |world| {
            world
                .get_resource::<State<PauseStates>>()
                .is_some_and(|pause| *pause.get() == PauseStates::Interface)
                && world
                    .get_resource::<InterfacePaneType>()
                    .is_some_and(|shown| *shown == pane)
        })
    }

    /// The player's root pose and speed.
    fn player_motion(world: &World) -> Option<(Vec3, f32)> {
        let mut query = world
            .try_query_filtered::<(&GlobalTransform, &LinearVelocity), With<PlayerSpaceshipMarker>>(
            )?;
        let (pose, velocity) = query.iter(world).next()?;
        Some((pose.translation(), velocity.0.length()))
    }

    fn rests_at(point: Vec3) -> Arc<Predicate> {
        when(move |world| {
            player_motion(world)
                .is_some_and(|(at, speed)| at.distance(point) < HOLD_ARRIVAL && speed < HOLD_REST)
        })
    }

    /// The tug's intake door progress, 1 fully open.
    fn intake_door(world: &World) -> Option<f32> {
        let mut intakes =
            world.try_query_filtered::<&SectionAnimations, With<CargoIntakeSectionMarker>>()?;
        intakes
            .iter(world)
            .next()?
            .cue_progress(SectionAnimationCue::IntakeDoor)
    }

    fn lock(world: &mut World, target: Entity) {
        let player = root(world, PLAYER_ID);
        world.entity_mut(player).insert(TravelLock(Some(target)));
    }

    /// Press or release whatever the tug's mining section is bound to,
    /// read live rather than hard-coded, so a rebind of the section still
    /// drives the real key.
    fn drive_mine_key(world: &mut World, phase: InputPhase) {
        let source = world
            .query::<&SpaceshipMiningInputBinding>()
            .iter(world)
            .next()
            .and_then(|binding| binding.0.first().copied())
            .expect("the tug's mining section is bound to a key");
        dispatch::press_source(world, source, phase);
    }

    fn press_mine_key(world: &mut World) {
        drive_mine_key(world, InputPhase::Press);
    }

    fn release_mine_key(world: &mut World) {
        drive_mine_key(world, InputPhase::Release);
    }

    /// Frame the bow, the beam and the rock's near face from starboard, level
    /// with the beam.
    fn frame_beam(world: &mut World) {
        let subject = (EMITTER_FACE + ROCK_NEAR_FACE) * 0.5;
        pose_camera(
            world,
            Meters3::from_engine(subject + Vec3::new(9.0, 0.0, 0.0)),
            Meters3::from_engine(subject),
        );
    }

    /// Frame the intake face and every canister in its reach from starboard,
    /// aft and above, far enough out to hold them all, and log how many there
    /// are: the pickup frame shows a tag and a line on each.
    fn frame_reach(world: &mut World) {
        let ship = root(world, PLAYER_ID);
        let reached: Vec<Entity> = world
            .resource::<CargoPickupReadiness>()
            .pairs
            .iter()
            .filter(|pair| pair.ship == ship && pair.in_reach)
            .map(|pair| pair.canister)
            .collect();
        let mut intakes = world
            .query_filtered::<(&GlobalTransform, &SectionCollider), With<CargoIntakeSectionMarker>>(
            );
        let (intake, collider) = intakes.iter(world).next().expect("the tug has an intake");
        let (face, _) = cargo_intake_face(intake.translation(), intake.rotation(), *collider);
        let mut canisters = world.query_filtered::<&GlobalTransform, With<CargoCanister>>();
        let points: Vec<Vec3> = reached
            .iter()
            .filter_map(|&canister| canisters.get(world, canister).ok())
            .map(GlobalTransform::translation)
            .chain([face])
            .collect();
        info!(
            "mine_and_sell: {} canisters in reach at the pickup frame",
            points.len() - 1
        );
        let subject = points.iter().sum::<Vec3>() / points.len() as f32;
        let extent = points
            .iter()
            .map(|point| point.distance(subject))
            .fold(0.0, f32::max);
        let eye = Vec3::new(4.0, 2.5, 4.0).normalize() * (2.2 * extent).max(6.0);
        pose_camera(
            world,
            Meters3::from_engine(subject + eye),
            Meters3::from_engine(subject),
        );
    }

    /// Frame the intake face and the canister over it from starboard, aft and
    /// above.
    fn frame_intake(world: &mut World) {
        let mut intakes = world
            .query_filtered::<(&GlobalTransform, &SectionCollider), With<CargoIntakeSectionMarker>>(
            );
        let (intake, collider) = intakes.iter(world).next().expect("the tug has an intake");
        let (face, normal) = cargo_intake_face(intake.translation(), intake.rotation(), *collider);
        let subject = face + normal * 0.6;
        pose_camera(
            world,
            Meters3::from_engine(subject + Vec3::new(4.0, 2.5, 4.0)),
            Meters3::from_engine(subject),
        );
    }

    /// Pause, frame and shoot one checkpoint, and wait for it.
    fn shoot_checkpoint(
        script: AutopilotPlugin<GameStates>,
        label: &str,
        frame: fn(&mut World),
        path: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        script
            .step(format!("frame the {label}"))
            .on_enter(move |world: &mut World| {
                set_paused(world, true);
                frame(world);
            })
            .until(frames(3))
            .add()
            .step(format!("shoot the {label}"))
            .on_enter(move |world: &mut World| shoot(world, path))
            .until(shot_written(path))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step(format!("resume after the {label}"))
            .on_enter(|world: &mut World| set_paused(world, false))
            .until(frames(1))
            .add()
    }

    /// Mine, take, dock and sell, checking the ledger at each hand-off.
    fn script() -> AutopilotPlugin<GameStates> {
        let script = AutopilotPlugin::<GameStates>::new()
            .step("load the tug, the rock and the trader")
            .enter(GameStates::Loading)
            .until(and(player_ship_present(), scenario_camera_present()))
            .deadline(STEP_DEADLINE)
            .add()
            .step("frame the rock")
            .on_enter(|world: &mut World| {
                frame_beam(world);
                hide_status_bar(world);
            })
            .until(and(scenario_is_built(), frames(10)))
            .deadline(STEP_DEADLINE)
            .add()
            .step("hold the mine key until enough ore is cut")
            .on_enter(press_mine_key)
            .until(when(|world| logged_corners(world) >= MINED_ORE_FLOOR))
            .deadline(STEP_DEADLINE)
            .add()
            .step("check the beam holds a hit")
            .on_enter(|world: &mut World| {
                // Paused until the release, so no further pulse pays.
                set_paused(world, true);
                let hit = world_has::<MiningBeamHit>(world);
                assert!(hit, "mine_and_sell: the paying beam holds a hit");
            })
            .until(frames(1))
            .add();
        let script = script
            .step("shoot the mining")
            .on_enter(|world: &mut World| shoot(world, MINING_SHOT))
            .until(shot_written(MINING_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step("release the mine key and wait for the canisters")
            .on_enter(|world: &mut World| {
                release_mine_key(world);
                set_paused(world, false);
            })
            .until(when(|world| {
                !world_has::<MinedOre>(world)
                    && !world_has::<MinedCanisterQueue>(world)
                    && !world_has::<MiningBeamHit>(world)
                    && !world.resource::<FlowProof>().canisters.is_empty()
            }))
            .deadline(STEP_DEADLINE)
            .add()
            .step("check the mined ore is all in canisters")
            .on_enter(|world: &mut World| {
                let log = world.resource::<PulseLog>().0.clone();
                info!("mine_and_sell: pulse log {log:?}");
                assert!(
                    log.iter().all(Result::is_ok),
                    "a pulse was refused: {log:?}"
                );
                let picked = check_ledger(world, "after the mining");
                assert_eq!(picked, 0, "nothing is picked up before the helm flies");
                let target = {
                    let mut proof = world.resource_mut::<FlowProof>();
                    let (&target, _) = proof
                        .canisters
                        .iter()
                        .max_by_key(|&(entity, ore)| (*ore, std::cmp::Reverse(*entity)))
                        .expect("the rock dropped a canister");
                    proof.target = Some(target);
                    target
                };
                info!("mine_and_sell: tracking canister {target:?}");
                *world.resource_mut::<Helm>() = Helm::Track { canister: target };
            })
            .until(frames(1))
            .add()
            .step("fly the intake under the canister until the door is open")
            .until(when(|world| {
                intake_door(world).is_some_and(|door| door >= 1.0)
            }))
            .deadline(FLIGHT_DEADLINE)
            .add();
        let script = shoot_checkpoint(script, "pickup", frame_reach, PICKUP_SHOT)
            .step("open the intake loop")
            .on_enter(|world: &mut World| loop_start(world, INTAKE_LOOP))
            .until(frames(1))
            .add()
            // The door shuts once no canister it can take is in range, so
            // every canister the pull brings in is aboard before the check.
            .step("wait for the pull to take the canister and the door to shut")
            .until(when(|world| {
                let proof = world.resource::<FlowProof>();
                proof.taken >= 1
                    && proof
                        .target
                        .is_some_and(|target| world.get_entity(target).is_err())
                    && intake_door(world) == Some(0.0)
            }))
            .deadline(FLIGHT_DEADLINE)
            .add()
            .step("check the take")
            .on_enter(check_take)
            .until(frames(1))
            .add()
            .step("hold the take to the end of the intake loop")
            .until(elapsed(INTAKE_LOOP_TAIL_SECS))
            .add()
            .step("close the intake loop")
            .on_enter(|world: &mut World| loop_end(world, INTAKE_LOOP))
            .until(loop_written(INTAKE_LOOP))
            .deadline(STEP_DEADLINE)
            .add();
        let script = shoot_checkpoint(script, "take", frame_intake, TAKEN_SHOT)
            .step("fly beside the berth")
            .on_enter(|world: &mut World| {
                *world.resource_mut::<Helm>() = Helm::Hold(BERTH_APPROACH);
            })
            .until(rests_at(BERTH_APPROACH))
            .deadline(FLIGHT_DEADLINE)
            .add()
            .step("fly onto the berth")
            .on_enter(|world: &mut World| {
                *world.resource_mut::<Helm>() = Helm::Hold(BERTH);
            })
            .until(rests_at(BERTH))
            .deadline(FLIGHT_DEADLINE)
            .add()
            .step("hand the ship back, lock the trader and press the dock key")
            .on_enter(|world: &mut World| {
                *world.resource_mut::<Helm>() = Helm::Off;
                let player = root(world, PLAYER_ID);
                world.entity_mut(player).remove::<Autopilot>();
                let trader = root(world, TRADER_ID);
                lock(world, trader);
                press_action("dock")(world);
            })
            .until(frames(1))
            .add()
            .step("let the key up and wait for the dock")
            .on_enter(release_action("dock"))
            .until(any_entity::<(With<PlayerSpaceshipMarker>, With<DockedShip>)>())
            .deadline(STEP_DEADLINE)
            .add()
            .step("check nothing moved on the way to the dock")
            .on_enter(|world: &mut World| {
                let collected = world.resource::<FlowProof>().collected;
                assert_eq!(Some(check_ledger(world, "docked")), collected);
                assert_eq!(
                    inventory(world, PLAYER_ID).count(&ORE.into()),
                    collected.unwrap()
                );
            })
            .until(frames(1))
            .add()
            .step("press the interface key")
            .on_enter(press_action("interface_toggle"))
            .until(frames(1))
            .add()
            .step("let the key up and wait for the interface")
            .on_enter(release_action("interface_toggle"))
            .until(the_interface_shows(InterfacePaneType::Map))
            .deadline(STEP_DEADLINE)
            .add()
            .click_named(
                "open the Inventory pane",
                "InterfaceTabInventory",
                ui_node_present("InventoryRowOwnbase/StoneOre"),
                STEP_DEADLINE,
            )
            .click_named(
                "sell: pick Stone ore",
                "InventoryRowOwnbase/StoneOre",
                ui_node_present("InventoryDraftConfirm"),
                STEP_DEADLINE,
            )
            .click_named(
                "sell: take all",
                "InventoryDraftMax",
                pointer_released(),
                STEP_DEADLINE,
            )
            .click_named(
                "sell: confirm",
                "InventoryDraftConfirm",
                the_sale_landed(),
                STEP_DEADLINE,
            )
            .step("check the Sell")
            .on_enter(check_sell)
            .until(frames(1))
            .add();
        script
            .step("shoot the Sell")
            .on_enter(|world: &mut World| shoot(world, SOLD_SHOT))
            .until(shot_written(SOLD_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
    }
}
