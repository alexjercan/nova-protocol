//! The harnessed walk: matched frames of both fields, real PDC fire on one
//! candidate and one current rock, real charges on three candidates, and
//! the save and rebuild check. Active only under `NOVA_AUTOPILOT`.

use std::sync::Arc;

use avian3d::prelude::{AngularVelocity, LinearVelocity, Position, RigidBody, Rotation};
use bevy::prelude::*;
use nova_protocol::{
    nova_debug::harness::{
        aim_screen_centre_at, force_capture_resolution, hide_dev_overlays, hide_hud, pose_camera,
        shoot, AutopilotPlugin, Predicate,
    },
    prelude::*,
};

use super::{
    demo_charge, rock::RockType, save_check, CandidateRock, Field, Readout, CHARGE_STANDOFF,
    CURRENT_RADIUS, CURRENT_ROW, FIELD,
};

type Script = AutopilotPlugin<GameStates>;

/// The candidate each type is judged on: the largest of that type.
fn representative(rock: RockType) -> usize {
    (0..FIELD.len())
        .filter(|&i| FIELD[i].2 == rock)
        .max_by(|&a, &b| FIELD[a].1.total_cmp(&FIELD[b].1))
        .expect("FIELD holds every type")
}

/// PDC fire goes into the largest rock, the one ahead of the ship.
const PDC_TARGET: usize = 2;
/// Paid damage on the PDC target before the gun stops: 150 shipped rounds.
const PDC_DAMAGE: f32 = 600.0;
/// Rounds that must reach the current game rock.
const CURRENT_ROUNDS: u32 = 150;

pub fn add(app: &mut App) {
    if std::env::var_os("NOVA_AUTOPILOT").is_none() {
        return;
    }
    app.init_resource::<HeldInput>();
    app.add_systems(
        Startup,
        (force_capture_resolution, hide_dev_overlays, hide_hud),
    );
    app.add_plugins(script());
}

#[derive(Resource, Default)]
struct HeldInput {
    combat: bool,
    fire: bool,
}

fn hold_inputs(world: &mut World, _elapsed: f32, _frame: u32) {
    let held = world.resource::<HeldInput>();
    let (combat, fire) = (held.combat, held.fire);
    if combat {
        drive_action(world, "combat_stance", InputPhase::Press);
    }
    if fire {
        world
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
    }
}

fn script() -> Script {
    let mut script = Script::new()
        .input(hold_inputs)
        .step("load the field")
        .enter(GameStates::Loading)
        .until(scenario_camera_present())
        .deadline(30.0)
        .add()
        .step("let the field assemble")
        .until(elapsed(1.5))
        .add()
        .step("pin the ship and stop the spin")
        .on_enter(pin_and_freeze)
        .add();

    script = frame(
        script,
        "frame the whole field",
        frame_field,
        "candidate-field.png",
    );
    for rock in RockType::ALL {
        let index = representative(rock);
        script = frame(
            script,
            "frame one candidate",
            move |world: &mut World| frame_candidate(world, index),
            pristine_name(rock),
        );
    }
    for (slot, &(kind, _)) in CURRENT_ROW.iter().enumerate() {
        script = frame(
            script,
            "frame one current rock",
            move |world: &mut World| frame_current(world, slot),
            current_name(kind, false),
        );
    }

    script = script
        .step("aim at the PDC target")
        .on_enter(|world: &mut World| aim_from_ship(world, FIELD[PDC_TARGET].0))
        .each(hold_aim(FIELD[PDC_TARGET].0))
        .until(weapons_are_hot())
        .deadline(10.0)
        .add()
        .step("hold PDC fire on the candidate")
        .on_enter(open_fire)
        .each(hold_aim(FIELD[PDC_TARGET].0))
        .until(candidate_paid(PDC_TARGET, PDC_DAMAGE))
        .deadline(30.0)
        .add()
        .step("cease fire")
        .on_enter(cease_fire)
        .until(elapsed(1.0))
        .add()
        .step("aim at the current rock")
        .on_enter(|world: &mut World| aim_from_ship(world, CURRENT_ROW[0].1))
        .each(hold_aim(CURRENT_ROW[0].1))
        .until(weapons_are_hot())
        .deadline(10.0)
        .add()
        .step("hold PDC fire on the current rock")
        .on_enter(open_fire)
        .each(hold_aim(CURRENT_ROW[0].1))
        .until(current_rounds(CURRENT_ROUNDS))
        .deadline(30.0)
        .add()
        .step("cease fire and set charges")
        .on_enter(cease_fire)
        .on_enter(set_charges)
        .until(elapsed(1.5))
        .add();

    for rock in RockType::ALL {
        let index = representative(rock);
        script = frame(
            script,
            "frame one damaged candidate",
            move |world: &mut World| frame_candidate(world, index),
            hit_name(rock),
        );
    }
    script = frame(
        script,
        "frame the shot current rock",
        |world: &mut World| frame_current(world, 0),
        current_name(CURRENT_ROW[0].0, true),
    );

    script = script
        .step("save and rebuild every candidate")
        .on_enter(report)
        .until(elapsed(0.5))
        .add();
    frame(
        script,
        "frame the damaged field",
        frame_field,
        "candidate-field-hit.png",
    )
}

fn frame(
    script: Script,
    label: &'static str,
    pose: impl Fn(&mut World) + Send + Sync + 'static,
    name: &'static str,
) -> Script {
    script
        .step(label)
        .on_enter(pose)
        .until(elapsed(0.9))
        .add()
        .step("capture")
        .on_enter(move |world: &mut World| {
            log_poses(world, name);
            shoot(world, name);
        })
        .until(elapsed(0.5))
        .add()
}

/// One digest of every candidate's drawn pose and every ship's pose, so two
/// runs can tell a moved body from a renderer difference.
fn log_poses(world: &mut World, name: &str) {
    let mut rocks = world.query_filtered::<&GlobalTransform, With<CandidateRock>>();
    let rock_bits: Vec<u32> = rocks
        .iter(world)
        .flat_map(|transform| transform.to_matrix().to_cols_array())
        .map(f32::to_bits)
        .collect();
    let mut ships = world.query_filtered::<&GlobalTransform, With<PlayerSpaceshipMarker>>();
    let ship_bits: Vec<u32> = ships
        .iter(world)
        .flat_map(|transform| transform.to_matrix().to_cols_array())
        .map(f32::to_bits)
        .collect();
    let fnv = |bits: &[u32]| {
        bits.iter().fold(0xcbf2_9ce4_8422_2325u64, |hash, &word| {
            (hash ^ u64::from(word)).wrapping_mul(0x100_0000_01b3)
        })
    };
    let mut drift = world.query::<(&CandidateRock, &Position, &Rotation, &AngularVelocity)>();
    let (mut turned, mut moved, mut spinning) = (0.0f32, 0.0f32, 0.0f32);
    for (rock, position, rotation, velocity) in drift.iter(world) {
        turned = turned.max(rotation.0.angle_between(rock.pose));
        let home = FIELD
            .iter()
            .map(|&(centre, ..)| centre.distance(position.0))
            .fold(f32::MAX, f32::min);
        moved = moved.max(home);
        spinning = spinning.max(velocity.0.length());
    }
    info!(
        "asteroid_surface_craters: poses at {name}: candidates {:016x} ship {:016x}; \
         worst turn {turned:e} rad, worst offset {moved:e}, worst spin {spinning:e}",
        fnv(&rock_bits),
        fnv(&ship_bits)
    );
}

fn pristine_name(rock: RockType) -> &'static str {
    match rock {
        RockType::Rock => "candidate-rock-pristine.png",
        RockType::Metal => "candidate-metal-pristine.png",
        RockType::Ice => "candidate-ice-pristine.png",
        RockType::Carbon => "candidate-carbon-pristine.png",
    }
}

fn hit_name(rock: RockType) -> &'static str {
    match rock {
        RockType::Rock => "candidate-rock-hit.png",
        RockType::Metal => "candidate-metal-hit.png",
        RockType::Ice => "candidate-ice-hit.png",
        RockType::Carbon => "candidate-carbon-hit.png",
    }
}

fn current_name(kind: &str, hit: bool) -> &'static str {
    match (kind, hit) {
        (KIND_ROCK, false) => "current-rock.png",
        (KIND_ROCK, true) => "current-rock-hit.png",
        (KIND_METAL, _) => "current-metal.png",
        (KIND_ICE, _) => "current-ice.png",
        (KIND_CARBON, _) => "current-carbon.png",
        _ => panic!("no capture name for current kind {kind}"),
    }
}

fn pin_and_freeze(world: &mut World) {
    let ships: Vec<Entity> = world
        .iter_entities()
        .filter(|entity| entity.contains::<PlayerSpaceshipMarker>())
        .map(|entity| entity.id())
        .collect();
    assert!(!ships.is_empty(), "the player ship did not spawn");
    for ship in ships {
        world.entity_mut(ship).insert(RigidBody::Static);
    }
    let rocks = world.resource::<Field>().rocks.clone();
    for rock in rocks {
        world
            .get_mut::<AngularVelocity>(rock)
            .expect("candidate spin")
            .0 = Vec3::ZERO;
        // How far a rock turned before this step depends on frame timing.
        let pose = world.get::<CandidateRock>(rock).expect("candidate").pose;
        world
            .get_mut::<Rotation>(rock)
            .expect("candidate rotation")
            .0 = pose;
        world
            .get_mut::<Transform>(rock)
            .expect("candidate transform")
            .rotation = pose;
    }
    for (index, rock) in world
        .resource::<Field>()
        .rocks
        .clone()
        .into_iter()
        .enumerate()
    {
        let drift = world
            .get::<LinearVelocity>(rock)
            .map_or(Vec3::ZERO, |velocity| velocity.0);
        let offset = world.get::<Position>(rock).expect("candidate position").0 - FIELD[index].0;
        if drift != Vec3::ZERO || offset != Vec3::ZERO {
            info!("asteroid_surface_craters: candidate {index} drifted {offset} at {drift} before the freeze");
        }
        if let Some(mut velocity) = world.get_mut::<LinearVelocity>(rock) {
            velocity.0 = Vec3::ZERO;
        }
        world
            .get_mut::<Position>(rock)
            .expect("candidate position")
            .0 = FIELD[index].0;
        world
            .get_mut::<Transform>(rock)
            .expect("candidate transform")
            .translation = FIELD[index].0;
    }
    world.resource_mut::<Field>().spinning = false;
    let baseline = AssetBaseline::take(world);
    world.insert_resource(baseline);
}

/// Asset counts and drawn handles before any shot, to show what fire
/// created.
#[derive(Resource)]
struct AssetBaseline {
    meshes: usize,
    materials: usize,
    images: usize,
    candidate_meshes: Vec<AssetId<Mesh>>,
    current_meshes: Vec<AssetId<Mesh>>,
}

impl AssetBaseline {
    fn take(world: &mut World) -> Self {
        let rocks = world.resource::<Field>().rocks.clone();
        let candidate_meshes = rocks
            .iter()
            .map(|&rock| world.get::<Mesh3d>(rock).expect("candidate mesh").0.id())
            .collect();
        let mut current = world.query_filtered::<&Mesh3d, With<DamageMarks>>();
        let current_meshes = current.iter(world).map(|mesh| mesh.0.id()).collect();
        Self {
            meshes: world.resource::<Assets<Mesh>>().len(),
            materials: world.resource::<Assets<StandardMaterial>>().len(),
            images: world.resource::<Assets<Image>>().len(),
            candidate_meshes,
            current_meshes,
        }
    }
}

/// Every frame looks from the ship's side, a little high and to port, so
/// the face the guns hit is the face in shot and the key light rakes it.
fn view_from_ship(target: Vec3, distance: f32) -> Vec3 {
    let toward_ship = (-target).normalize();
    target + (toward_ship + Vec3::new(-0.25, 0.3, 0.0)).normalize() * distance
}

fn frame_field(world: &mut World) {
    pose_camera(
        world,
        Meters3::from_engine(Vec3::new(10.0, 40.0, 70.0)),
        Meters3::from_engine(Vec3::new(10.0, -5.0, -135.0)),
    );
}

fn frame_candidate(world: &mut World, index: usize) {
    let entity = world.resource::<Field>().rocks[index];
    let reach = world
        .get::<CandidateRock>(entity)
        .expect("candidate")
        .body
        .reach();
    let centre = FIELD[index].0;
    pose_camera(
        world,
        Meters3::from_engine(view_from_ship(centre, reach * 3.0)),
        Meters3::from_engine(centre),
    );
}

fn frame_current(world: &mut World, slot: usize) {
    let centre = CURRENT_ROW[slot].1;
    // The same framing rule as a candidate, at the shipped geometric reach.
    let reach =
        CURRENT_RADIUS * 0.5 * (ASTEROID_GEOMETRIC_FACTOR_MIN + ASTEROID_GEOMETRIC_FACTOR_MAX);
    pose_camera(
        world,
        Meters3::from_engine(view_from_ship(centre, reach * 3.0)),
        Meters3::from_engine(centre),
    );
}

/// The idiom `carve_asteroids` fires with: the camera stands just ahead of
/// and above the pinned ship, looking at the target. [`hold_aim`] turns the
/// turrets.
fn aim_from_ship(world: &mut World, target: Vec3) {
    let ahead = target.normalize() * 4.0 + Vec3::Y * 5.0;
    pose_camera(
        world,
        Meters3::from_engine(ahead),
        Meters3::from_engine(target),
    );
    world.resource_mut::<HeldInput>().combat = true;
}

/// The turrets follow the player's look rig, not the scenario camera that
/// [`pose_camera`] moves, so the rig is held on the target every frame. A
/// step's `each` replaces the script's input hook, so this holds the inputs
/// too.
fn hold_aim(target: Vec3) -> impl Fn(&mut World, f32, u32) + Send + Sync + 'static {
    move |world: &mut World, elapsed, frame| {
        hold_inputs(world, elapsed, frame);
        aim_screen_centre_at(world, target);
    }
}

fn open_fire(world: &mut World) {
    world.resource_mut::<HeldInput>().fire = true;
}

fn cease_fire(world: &mut World) {
    let mut held = world.resource_mut::<HeldInput>();
    held.fire = false;
    held.combat = false;
    world
        .resource_mut::<ButtonInput<MouseButton>>()
        .release(MouseButton::Left);
    release_action("combat_stance")(world);
}

fn weapons_are_hot() -> Arc<Predicate> {
    Arc::new(|world: &World| {
        world
            .try_query_filtered::<&WeaponsHot, With<PlayerSpaceshipMarker>>()
            .is_some_and(|mut query| query.iter(world).any(|hot| hot.0))
    })
}

fn candidate_paid(index: usize, damage: f32) -> Arc<Predicate> {
    Arc::new(move |world: &World| {
        let entity = world.resource::<Field>().rocks[index];
        world
            .get::<CandidateRock>(entity)
            .is_some_and(|rock| rock.damage >= damage)
    })
}

fn current_rounds(rounds: u32) -> Arc<Predicate> {
    Arc::new(move |world: &World| world.resource::<Readout>().current_hits >= rounds)
}

/// One demo charge on the metal, ice and carbon candidates, on the face the
/// close-up frames.
fn set_charges(world: &mut World) {
    for rock in [RockType::Metal, RockType::Ice, RockType::Carbon] {
        let index = representative(rock);
        let entity = world.resource::<Field>().rocks[index];
        let position = world.get::<Position>(entity).expect("candidate position").0;
        let rotation = world.get::<Rotation>(entity).expect("candidate rotation").0;
        let reach = world
            .get::<CandidateRock>(entity)
            .expect("candidate")
            .body
            .reach();
        let view = (view_from_ship(position, 1.0) - position).normalize();
        let to_body = rotation.inverse();
        let contact = world
            .get::<CandidateRock>(entity)
            .expect("candidate")
            .body
            .contact(to_body * (view * reach * 2.0), to_body * -view)
            .expect("the view ray meets the candidate");
        let at = position + rotation * (contact.point + contact.normal * CHARGE_STANDOFF);
        demo_charge(&mut world.commands(), entity, at);
    }
    world.flush();
}

fn report(world: &mut World) {
    let report = save_check(world);
    let readout = world.resource::<Readout>();
    info!(
        "asteroid_surface_craters: {} rounds landed, {} hull-only, {} current-rock hits, \
         {} mesh writes for {} faces",
        readout.landed,
        readout.hull_only,
        readout.current_hits,
        readout.mesh_writes,
        readout.faces_written
    );
    assert!(report.stamps > 0, "the walk left no craters to save");
    assert!(
        readout.landed > 0,
        "no real round reached a candidate surface"
    );
    world.resource_mut::<Readout>().last_save = Some(report);

    // Every charge must leave a crater on its own rock; the walk frames them.
    let rocks = world.resource::<Field>().rocks.clone();
    for rock in [RockType::Metal, RockType::Ice, RockType::Carbon] {
        let candidate = world
            .get::<CandidateRock>(rocks[representative(rock)])
            .expect("candidate");
        assert!(
            !candidate.body.stamps().is_empty(),
            "the demo charge left no crater on the {} candidate",
            rock.label()
        );
    }
    for (index, &rock) in rocks.iter().enumerate() {
        let candidate = world.get::<CandidateRock>(rock).expect("candidate");
        let recipe = candidate.body.recipe();
        info!(
            "asteroid_surface_craters: candidate {index} {} seed {:08X} stamps {} save {} B digest {:016x}",
            recipe.rock.label(),
            recipe.seed,
            candidate.body.stamps().len(),
            candidate.body.encode().len(),
            candidate.body.digest()
        );
    }

    let after = AssetBaseline::take(world);
    let mut materials =
        world.query_filtered::<&MeshMaterial3d<StandardMaterial>, With<CandidateRock>>();
    let mut shared: Vec<_> = materials
        .iter(world)
        .map(|material| material.0.id())
        .collect();
    shared.sort();
    shared.dedup();
    let before = world.resource::<AssetBaseline>();
    assert_eq!(
        after.candidate_meshes, before.candidate_meshes,
        "a candidate rock drew a new mesh asset; craters must write the spawned one in place"
    );
    assert_eq!(
        shared.len(),
        RockType::ALL.len(),
        "candidates must share one material per type"
    );
    let replaced = after
        .current_meshes
        .iter()
        .filter(|id| !before.current_meshes.contains(id))
        .count();
    info!(
        "asteroid_surface_craters: assets meshes {} -> {}, materials {} -> {}, images {} -> {};          candidate mesh handles unchanged {}/{}; candidate materials {}; current-rock mesh handles replaced {replaced}/{}",
        before.meshes,
        after.meshes,
        before.materials,
        after.materials,
        before.images,
        after.images,
        after.candidate_meshes.len(),
        before.candidate_meshes.len(),
        shared.len(),
        after.current_meshes.len(),
    );
}
