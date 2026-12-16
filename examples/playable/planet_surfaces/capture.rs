//! The harnessed walk: matched current/candidate frames of each world at
//! far, orbit and near range, feature isolation (air, water, lava, craters),
//! seed B and back, a ship-in-frame shot, and a real radar lock and orbit
//! autopilot. Active only under `NOVA_AUTOPILOT`.

use std::sync::Arc;

use avian3d::prelude::RigidBody;
use bevy::prelude::*;
use nova_protocol::{
    nova_debug::harness::{
        force_capture_resolution, hide_dev_overlays, hide_hud, keep_centred_on, pose_camera,
        press_action, release_action, scenario_object, shoot, AutopilotPlugin, Predicate,
    },
    prelude::*,
};

use super::{
    apply_toggles, jump_to_standoff,
    materials::AtmosphereMaterial,
    reseed, select_body, standoff_direction,
    terrain::{BodyType, Feature, Field, Options},
    BodySpec, Toggles, Worlds, BODIES,
};
use crate::materials::LiquidMaterial;

type Script = AutopilotPlugin<GameStates>;

/// The key light's direction to the light, from `ThreePointRig`'s key offset.
fn key_light() -> Vec3 {
    Vec3::new(-60.0, 50.0, 60.0).normalize()
}

pub fn add(app: &mut App) {
    if std::env::var_os("NOVA_AUTOPILOT").is_none() {
        return;
    }
    app.add_systems(
        Startup,
        (force_capture_resolution, hide_dev_overlays, hide_hud),
    );
    app.add_plugins(script());
}

fn script() -> Script {
    let mut script = Script::new()
        .step("load the worlds")
        .enter(GameStates::Loading)
        .until(scenario_camera_present())
        .deadline(60.0)
        .add()
        .step("attach the candidates")
        .until(worlds_ready())
        .deadline(60.0)
        .add()
        .step("pin the ship and hold the liquids still")
        .on_enter(pin_and_hold)
        .until(elapsed(1.0))
        .add();

    for (index, spec) in BODIES.iter().enumerate() {
        for (range, pose) in [
            ("far", far as fn(&mut World, usize)),
            ("orbit", orbit),
            ("near", near),
        ] {
            for candidate in variants(spec) {
                script = frame(
                    script,
                    move |world: &mut World| {
                        set(world, |t| t.candidate = candidate);
                        select_body(world, index);
                        pose(world, index);
                    },
                    shot_name(spec, range, if candidate { "candidate" } else { "current" }),
                );
            }
        }
    }

    // Feature isolation: the same candidate frame with one part switched off.
    script = frame(
        script,
        |world: &mut World| {
            set(world, |t| t.atmosphere = false);
            orbit(world, 0);
        },
        "ocean-orbit-candidate-noair.png",
    );
    script = frame(
        script,
        |world: &mut World| {
            set(world, |t| {
                t.atmosphere = true;
                t.liquids = false;
            });
            orbit(world, 0);
        },
        "ocean-orbit-candidate-nowater.png",
    );
    script = frame(
        script,
        |world: &mut World| near(world, 0),
        "ocean-near-candidate-nowater.png",
    );
    script = frame(
        script,
        |world: &mut World| coast(world),
        "ocean-coast-candidate-nowater.png",
    );
    script = frame(
        script,
        |world: &mut World| near(world, 1),
        "volcanic-near-candidate-nolava.png",
    );
    script = frame(
        script,
        |world: &mut World| {
            set(world, |t| {
                t.liquids = true;
                t.craters = false;
            });
            near(world, 2);
        },
        "barren-near-candidate-nocraters.png",
    );
    script = frame(
        script,
        |world: &mut World| orbit(world, 2),
        "barren-orbit-candidate-nocraters.png",
    );
    script = frame(
        script,
        |world: &mut World| {
            set(world, |t| t.craters = true);
            coast(world);
        },
        "ocean-coast-candidate.png",
    );
    script = frame(
        script,
        |world: &mut World| {
            set(world, |t| t.candidate = false);
            coast(world);
        },
        "ocean-coast-current.png",
    );
    script = frame(
        script,
        |world: &mut World| {
            set(world, |t| t.candidate = true);
            limb(world, 0);
        },
        "ocean-limb-candidate.png",
    );
    script = frame(
        script,
        |world: &mut World| {
            set(world, |t| t.atmosphere = false);
            limb(world, 0);
        },
        "ocean-limb-candidate-noair.png",
    );
    script = frame(
        script,
        |world: &mut World| {
            set(world, |t| {
                t.atmosphere = true;
                t.candidate = false;
            });
            limb(world, 0);
        },
        "ocean-limb-current.png",
    );

    // Seed B, then back to A: same handles, new surfaces, then the A digests
    // again.
    script = script
        .step("record seed A")
        .on_enter(|world: &mut World| record_digests(world, "A"))
        .until(elapsed(0.2))
        .add();
    for (index, spec) in BODIES.iter().enumerate() {
        for candidate in variants(spec) {
            script = frame(
                script,
                move |world: &mut World| {
                    set(world, |t| {
                        t.alternate = true;
                        t.candidate = candidate;
                    });
                    orbit(world, index);
                },
                shot_name(
                    spec,
                    "orbit-seedb",
                    if candidate { "candidate" } else { "current" },
                ),
            );
        }
    }
    script = script
        .step("record seed B, return to seed A")
        .on_enter(|world: &mut World| {
            record_digests(world, "B");
            set(world, |t| {
                t.alternate = false;
                t.candidate = true;
            });
            record_digests(world, "A again");
            check_digests(world);
            check_in_place(world);
        })
        .until(elapsed(0.5))
        .add();
    for index in [0, 3, 4, 5] {
        script = frame(
            script,
            move |world: &mut World| orbit(world, index),
            shot_name(&BODIES[index], "orbit", "candidate-again"),
        );
    }

    // The ship in frame under the same light: the chase camera at the
    // matched standoff of each world.
    for (index, spec) in BODIES.iter().enumerate() {
        script = frame(
            script,
            move |world: &mut World| {
                jump_to_standoff(world, index);
                release_camera(world);
            },
            shot_name(spec, "chase", "candidate"),
        );
    }

    // A real orbit: lock the barren world on the radar and press orbit.
    script = script
        .step("free the ship at the barren standoff")
        .on_enter(|world: &mut World| {
            jump_to_standoff(world, 2);
            release_camera(world);
            set_ship_body(world, RigidBody::Dynamic);
        })
        .each(keep_centred_on(scenario_object("barren")))
        .until(elapsed(1.5))
        .add()
        .step("hold the radar onto the barren world")
        .on_enter(press_action("radar_hold"))
        .each(keep_centred_on(scenario_object("barren")))
        .until(elapsed(3.0))
        .add()
        .step("release the radar")
        .on_enter(release_action("radar_hold"))
        .until(elapsed(0.5))
        .add()
        .step("check the lock")
        .on_enter(log_lock)
        .until(locked_on("barren"))
        .deadline(5.0)
        .add()
        .step("engage the orbit autopilot")
        .on_enter(press_action("autopilot_orbit"))
        .until(orbiting())
        .deadline(5.0)
        .add()
        .step("release the orbit key and fly")
        .on_enter(release_action("autopilot_orbit"))
        .until(elapsed(12.0))
        .add()
        .step("capture the orbit")
        .on_enter(|world: &mut World| {
            log_orbit(world);
            shoot(world, "barren-orbit-autopilot.png");
        })
        .until(shot_written("barren-orbit-autopilot.png"))
        .deadline(10.0)
        .add()
        .step("fly on in orbit")
        .until(elapsed(10.0))
        .add()
        .step("check update stability")
        .on_enter(|world: &mut World| {
            log_orbit(world);
            report(world);
        })
        .until(elapsed(0.2))
        .add();
    script
}

fn frame(
    script: Script,
    pose: impl Fn(&mut World) + Send + Sync + 'static,
    name: &'static str,
) -> Script {
    script
        .step("frame")
        .on_enter(pose)
        .until(elapsed(1.0))
        .add()
        .step("capture")
        .on_enter(move |world: &mut World| {
            log_frame(world, name);
            shoot(world, name);
        })
        .until(shot_written(name))
        .deadline(10.0)
        .add()
}

fn variants(spec: &BodySpec) -> impl Iterator<Item = bool> {
    let matched = spec.body.has_comparison();
    [false, true]
        .into_iter()
        .filter(move |&candidate| candidate || matched)
}

fn shot_name(spec: &BodySpec, range: &str, which: &str) -> &'static str {
    Box::leak(format!("{}-{range}-{which}.png", spec.id).into_boxed_str())
}

fn worlds_ready() -> Arc<Predicate> {
    Arc::new(|world: &World| world.contains_resource::<Worlds>())
}

/// Change the toggles and apply them now, with a reseed if the seed moved.
fn set(world: &mut World, change: impl FnOnce(&mut Toggles)) {
    let before = *world.resource::<Toggles>();
    let mut after = before;
    change(&mut after);
    *world.resource_mut::<Toggles>() = after;
    if before.alternate != after.alternate {
        reseed(world, after.alternate);
    }
    apply_toggles(world, after);
    if before != after && world.contains_resource::<AssetBaseline>() {
        check_in_place(world);
        let gas = world
            .resource::<Worlds>()
            .entries
            .iter()
            .find(|entry| entry.spec.body == BodyType::Gas)
            .expect("gas fixture spawned");
        assert_eq!(
            world.get::<Visibility>(gas.current),
            Some(&Visibility::Hidden)
        );
        assert_eq!(
            world.get::<Visibility>(gas.candidate),
            Some(&Visibility::Inherited)
        );
    }
}

fn pin_and_hold(world: &mut World) {
    set_ship_body(world, RigidBody::Static);
    set(world, |t| t.moving = false);
    let baseline = AssetBaseline::take(world);
    info!(
        "planet_surfaces: baseline assets meshes {}, standard materials {}, liquid materials {}, \
         atmosphere materials {}, planet materials {}, images {}, rss {} kB",
        baseline.meshes,
        baseline.standard,
        baseline.liquid,
        baseline.air,
        baseline.planet,
        baseline.images,
        rss_kb()
    );
    world.insert_resource(baseline);
    let worlds = world.resource::<Worlds>();
    for entry in &worlds.entries {
        let s = entry.stats();
        info!(
            "planet_surfaces: {} seed {} candidate {} faces facet {:.1} m liquid {:.1}% craters {} \
             radius {:.4}..{:.4} collider {:.4} digest {:016x}",
            entry.spec.id,
            entry.spec.seed,
            s.faces,
            s.facet_m,
            100.0 * s.liquid_share,
            s.craters,
            s.radius_min,
            s.radius_max,
            s.collider,
            s.digest
        );
    }
}

fn set_ship_body(world: &mut World, body: RigidBody) {
    let ships: Vec<Entity> = world
        .query_filtered::<Entity, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>()
        .iter(world)
        .collect();
    assert!(!ships.is_empty(), "the player ship did not spawn");
    for ship in ships {
        world.entity_mut(ship).insert(body);
    }
}

/// Hand the scenario camera back to the chase rig.
fn release_camera(world: &mut World) {
    let cameras: Vec<Entity> = world
        .query_filtered::<Entity, With<ScenarioCameraMarker>>()
        .iter(world)
        .collect();
    for camera in cameras {
        world.entity_mut(camera).remove::<ScriptedCameraPose>();
    }
}

fn centre(index: usize) -> Vec3 {
    BODIES[index].centre
}

fn radius(index: usize) -> f32 {
    BODIES[index].radius.get()
}

/// The whole disc small in frame, from the matched direction.
fn far(world: &mut World, index: usize) {
    let at = centre(index) + standoff_direction() * radius(index) * 9.0;
    pose_camera(world, Meters3(at), Meters3(centre(index)));
}

/// The matched standoff: three mean radii out on the lit three-quarter side.
fn orbit(world: &mut World, index: usize) {
    select_body(world, index);
    let at = centre(index) + standoff_direction() * radius(index) * 3.0;
    pose_camera(world, Meters3(at), Meters3(centre(index)));
}

/// Low over each world's own feature on the lit side: the ocean world's
/// highest range, the volcanic world's lava shore, the barren world's largest
/// crater.
fn near(world: &mut World, index: usize) {
    let feature = match BODIES[index].body {
        BodyType::Ocean => Feature::Peak,
        BodyType::Volcanic => Feature::Shore,
        BodyType::Barren => Feature::Crater,
        BodyType::Ice => Feature::Fissure,
        BodyType::Arid => Feature::Mesa,
        BodyType::Gas => {
            let (c, r) = (centre(index), radius(index));
            let seed = BODIES[index]
                .recipe(world.resource::<Toggles>().alternate)
                .seed;
            let up = crate::gas::storm_direction(seed);
            let at = c + (up * 1.65 + key_light() * 0.22) * r;
            pose_camera(world, Meters3(at), Meters3(c + up * r));
            return;
        }
    };
    close_up(world, index, feature);
}

/// The ocean world's coast, from the same height.
fn coast(world: &mut World) {
    close_up(world, 0, Feature::Shore);
}

/// About 200 m up and 450 m back from a seeded feature, looking down at it,
/// with the horizon in the top of the frame.
fn close_up(world: &mut World, index: usize, feature: Feature) {
    select_body(world, index);
    let (c, r) = (centre(index), radius(index));
    let alternate = world.resource::<Toggles>().alternate;
    let lit = (standoff_direction() + key_light()).normalize();
    let up = Field::new(BODIES[index].recipe(alternate), Options { craters: true })
        .feature(feature, lit);
    let back = (standoff_direction() - up * standoff_direction().dot(up)).normalize();
    let (height, offset) = if matches!(feature, Feature::Fissure | Feature::Mesa) {
        (1.29, 0.20)
    } else {
        (1.22, 0.50)
    };
    let at = c + up * r * height + back * r * offset;
    info!(
        "planet_surfaces: close-up on {} {feature:?} at direction {up}",
        BODIES[index].id
    );
    pose_camera(world, Meters3(at), Meters3(c + up * r));
}

/// Side-on to the terminator, so the lit limb and the night limb are both in
/// frame: the air's whole job.
fn limb(world: &mut World, index: usize) {
    select_body(world, index);
    let (c, r) = (centre(index), radius(index));
    let light = key_light();
    let side = light.cross(Vec3::Y).normalize();
    let at = c + (side * 0.9 + light * 0.25).normalize() * r * 2.4;
    pose_camera(world, Meters3(at), Meters3(c));
}

/// One digest of the drawn poses, so two runs can tell a moved camera from a
/// renderer difference.
fn log_frame(world: &mut World, name: &str) {
    let mut cameras = world.query_filtered::<&GlobalTransform, With<ScenarioCameraMarker>>();
    let bits: Vec<u32> = cameras
        .iter(world)
        .flat_map(|transform| transform.to_matrix().to_cols_array())
        .map(f32::to_bits)
        .collect();
    let digest = bits.iter().fold(0xcbf2_9ce4_8422_2325u64, |hash, &word| {
        (hash ^ u64::from(word)).wrapping_mul(0x100_0000_01b3)
    });
    let toggles = *world.resource::<Toggles>();
    info!("planet_surfaces: frame {name}: camera {digest:016x} toggles {toggles:?}");
}

#[derive(Resource, Default)]
struct Digests(Vec<(&'static str, Vec<u64>)>);

fn record_digests(world: &mut World, label: &'static str) {
    let digests: Vec<u64> = world
        .resource::<Worlds>()
        .entries
        .iter()
        .map(|entry| entry.stats().digest)
        .collect();
    info!("planet_surfaces: seed {label} digests {digests:016x?}");
    world
        .get_resource_or_insert_with(Digests::default)
        .0
        .push((label, digests));
}

fn check_digests(world: &mut World) {
    let digests = &world.resource::<Digests>().0;
    let find = |label: &str| {
        digests
            .iter()
            .find(|(l, _)| *l == label)
            .map(|(_, d)| d.clone())
            .expect("recorded")
    };
    let (a, b, again) = (find("A"), find("B"), find("A again"));
    assert_eq!(a, again, "seed A rebuilt differently after B");
    for (index, (x, y)) in a.iter().zip(&b).enumerate() {
        assert_ne!(
            x, y,
            "{}: seed B drew the same surface as A",
            BODIES[index].id
        );
    }
    info!("planet_surfaces: seed A == A again, every world differs at seed B");
}

fn locked_on(id: &'static str) -> Arc<Predicate> {
    Arc::new(move |world: &World| {
        let Some(mut ships) =
            world.try_query_filtered::<&TravelLock, With<PlayerSpaceshipMarker>>()
        else {
            return false;
        };
        ships.iter(world).filter_map(|lock| lock.0).any(|locked| {
            world
                .get::<EntityId>(locked)
                .is_some_and(|name| name.0 == id)
        })
    })
}

fn log_lock(world: &mut World) {
    let mut ships = world.query_filtered::<&TravelLock, With<PlayerSpaceshipMarker>>();
    let locked: Vec<Option<Entity>> = ships.iter(world).map(|lock| lock.0).collect();
    for target in locked {
        let name = target.and_then(|entity| world.get::<EntityId>(entity).map(|id| id.0.clone()));
        info!("planet_surfaces: travel lock {target:?} named {name:?}");
    }
}

fn orbiting() -> Arc<Predicate> {
    Arc::new(|world: &World| {
        world
            .try_query_filtered::<&Autopilot, With<PlayerSpaceshipMarker>>()
            .is_some_and(|mut query| {
                query
                    .iter(world)
                    .any(|pilot| matches!(pilot.action, AutopilotAction::Orbit { .. }))
            })
    })
}

fn log_orbit(world: &mut World) {
    let spec = &BODIES[2];
    let mut ships = world
        .query_filtered::<(&GlobalTransform, Option<&Autopilot>), With<PlayerSpaceshipMarker>>();
    for (transform, pilot) in ships.iter(world) {
        let distance =
            Meters::from_engine(transform.translation().distance(spec.centre / 10.0)).get();
        info!(
            "planet_surfaces: orbit {} m from the barren centre ({:.0} m over the collider), autopilot {:?}",
            distance.round(),
            distance - spec.radius.get() * (1.0 + PlanetType::BarrenRock.relief()),
            pilot.map(|pilot| (&pilot.action, &pilot.phase))
        );
    }
}

/// Asset counts before the walk: the seed swaps and toggles must not grow
/// them.
#[derive(Resource)]
struct AssetBaseline {
    meshes: usize,
    standard: usize,
    liquid: usize,
    air: usize,
    planet: usize,
    images: usize,
}

impl AssetBaseline {
    fn take(world: &World) -> Self {
        Self {
            meshes: world.resource::<Assets<Mesh>>().len(),
            standard: world.resource::<Assets<StandardMaterial>>().len(),
            liquid: world.resource::<Assets<LiquidMaterial>>().len(),
            air: world.resource::<Assets<AtmosphereMaterial>>().len(),
            planet: world.resource::<Assets<PlanetSurfaceMaterial>>().len(),
            images: world.resource::<Assets<Image>>().len(),
        }
    }
}

/// Resident set size from `/proc/self/statm`, kilobytes. Linux only; zero
/// elsewhere.
fn rss_kb() -> u64 {
    std::fs::read_to_string("/proc/self/statm")
        .ok()
        .and_then(|statm| statm.split_whitespace().nth(1)?.parse::<u64>().ok())
        .map_or(0, |pages| pages * 4)
}

/// Every toggle and both seed swaps have run: they must have written into
/// the existing assets, not added or dropped any.
fn check_in_place(world: &mut World) {
    let after = AssetBaseline::take(world);
    let before = world.resource::<AssetBaseline>();
    info!(
        "planet_surfaces: after toggles and seed swaps meshes {} -> {}, liquid {} -> {}, \
         atmosphere {} -> {}, planet {} -> {}",
        before.meshes,
        after.meshes,
        before.liquid,
        after.liquid,
        before.air,
        after.air,
        before.planet,
        after.planet,
    );
    assert_eq!(
        (before.meshes, before.liquid, before.air, before.planet),
        (after.meshes, after.liquid, after.air, after.planet),
        "a toggle or a seed swap created or dropped a surface asset; they must write in place"
    );
}

/// After the lock and the orbit. The radar and orbit HUD add their own
/// meshes, materials and images, so only the surface materials are held
/// here; the mesh count was held by `check_in_place` before the lock.
fn report(world: &mut World) {
    let after = AssetBaseline::take(world);
    let before = world.resource::<AssetBaseline>();
    info!(
        "planet_surfaces: assets meshes {} -> {}, standard materials {} -> {}, liquid {} -> {}, \
         atmosphere {} -> {}, planet {} -> {}, images {} -> {}, rss {} kB",
        before.meshes,
        after.meshes,
        before.standard,
        after.standard,
        before.liquid,
        after.liquid,
        before.air,
        after.air,
        before.planet,
        after.planet,
        before.images,
        after.images,
        rss_kb()
    );
    assert_eq!(
        (before.liquid, before.air, before.planet),
        (after.liquid, after.air, after.planet),
        "flying the orbit created or dropped a surface material"
    );
}
