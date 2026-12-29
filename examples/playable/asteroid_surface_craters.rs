//! asteroid_surface_craters: fly a real ship through a candidate asteroid
//! field and shoot it.
//!
//! The candidate drops the photo texture for one flat palette colour per
//! face, in the faceted style the ships already use, and drops the voxel
//! remesh for stamps that move the existing vertices. Design and evidence:
//! `tasks/20261215-121601/asteroid-surface-design.html`.
//!
//! - Ahead: twelve candidate rocks of four types, 30 m to 140 m across the
//!   nominal radius, each seeded from a stable ID as the game seeds bodies.
//! - To starboard: the four current game kinds, spawned through the real
//!   scenario path. That row is the before picture and keeps the game's
//!   own carve.
//!
//! Hits come from the game's own rounds and from `apply_damage`: the example
//! only listens to `SurfaceImpact`. Impact sparks are thrown at the contact. The game's
//! juice throws them at the struck collider's origin, which on an asteroid is
//! its centre; that is task 20261215-121606, so this example mutes the juice
//! burst instead of showing the wrong one.
//!
//! Controls are the game's flight controls, plus:
//! - RMB raise weapons, LMB fire both PDC turrets. Ammunition is unlimited.
//! - K: demo charge on the rock under the screen centre.
//! - L: save every candidate rock to bytes, rebuild it from those bytes, and
//!   check the rebuild is bit-identical to what is on screen.
//! - N: clear all candidate damage.
//! - P: pause or resume the candidates' slow spin.
//!
//! ```text
//! cargo run --example asteroid_surface_craters
//! cargo run --example asteroid_surface_craters -- --verify
//! cargo run --example asteroid_surface_craters -- --measure
//! NOVA_AUTOPILOT=1 NOVA_CAPTURE=1 cargo run --example asteroid_surface_craters --features debug
//! ```
//!
//! `--verify` runs the geometry and save audit without a window.
//! `--measure` times each update path against a full rebuild. The
//! autopilot fires real PDC rounds and charges, checks save and rebuild, and
//! shoots the review frames.

#[cfg(feature = "debug")]
#[path = "asteroid_surface_craters/capture.rs"]
mod capture;
#[path = "../screenshots/shared/kit.rs"]
mod kit;
#[path = "asteroid_surface_craters/rock.rs"]
mod rock;

use std::collections::BTreeMap;

use avian3d::prelude::{
    AngularVelocity, Collider, Position, RigidBody, Rotation, SpatialQuery, SpatialQueryFilter,
    TransformInterpolation,
};
use bevy::prelude::*;
use clap::Parser;
use nova_protocol::prelude::*;
use rock::{Body, Recipe, RockType};

#[derive(Parser)]
#[command(name = "asteroid_surface_craters")]
#[command(about = "Fly and shoot a candidate asteroid field: flat palette surfaces and vertex craters", long_about = None)]
struct Cli {
    /// Run the headless geometry and save audit, then exit.
    #[arg(long)]
    verify: bool,
    /// Time each update path against a full rebuild, then exit.
    #[arg(long)]
    measure: bool,
}

const PLAYER_ID: &str = "player";

/// Candidate rocks: centre, nominal radius and type, engine units. The ship
/// spawns at the origin facing -Z.
const FIELD: [(Vec3, f32, RockType); 12] = [
    (Vec3::new(-30.0, 6.0, -70.0), 6.0, RockType::Rock),
    (Vec3::new(26.0, -8.0, -78.0), 4.5, RockType::Ice),
    (Vec3::new(0.0, 0.0, -125.0), 14.0, RockType::Rock),
    (Vec3::new(-62.0, -14.0, -128.0), 8.0, RockType::Metal),
    (Vec3::new(54.0, 12.0, -132.0), 9.0, RockType::Carbon),
    (Vec3::new(-22.0, 32.0, -160.0), 5.0, RockType::Ice),
    (Vec3::new(34.0, -34.0, -168.0), 7.0, RockType::Metal),
    (Vec3::new(-66.0, 22.0, -200.0), 11.0, RockType::Ice),
    (Vec3::new(72.0, -6.0, -212.0), 12.0, RockType::Rock),
    (Vec3::new(8.0, -30.0, -92.0), 3.0, RockType::Carbon),
    (Vec3::new(-38.0, -38.0, -96.0), 3.5, RockType::Rock),
    (Vec3::new(18.0, 34.0, -104.0), 4.0, RockType::Metal),
];

/// The current game kinds, through the real scenario path, at the nominal
/// radius a shipped arena uses. Their surface reaches 3.5x to 6x past it.
const CURRENT_RADIUS: f32 = 2.5;
const CURRENT_ROW: [(&str, Vec3); 4] = [
    (KIND_ROCK, Vec3::new(150.0, 0.0, -60.0)),
    (KIND_METAL, Vec3::new(150.0, 0.0, -105.0)),
    (KIND_ICE, Vec3::new(150.0, 0.0, -150.0)),
    (KIND_CARBON, Vec3::new(150.0, 0.0, -195.0)),
];

/// The demo charge: one explosive hit, set this far off the skin like a
/// contact fuze.
const CHARGE_DAMAGE: f32 = 1500.0;
const CHARGE_STANDOFF: f32 = 1.0;

/// A rock's mesh is written at most this often (seconds). A held burst lands
/// about a hundred rounds a second (the autopilot walk); the crater may lag
/// one tenth of a second, and the GPU gets one upload per rock per tenth
/// instead of one per round.
const MESH_WRITE_INTERVAL: f32 = 0.1;

/// How far back along a round's course the surface ray starts, engine units.
/// The round met the convex hull; the drawn surface is at or under it, and a
/// crater rim can stand slightly proud of it.
const RAY_BACKOFF: f32 = 1.5;

const SPARKS_PER_ROUND: u32 = 5;
const SPARKS_PER_CHARGE: u32 = 28;
const CHIPS_PER_ROUND: u32 = 2;
const CHIPS_PER_CHARGE: u32 = 20;
const MAX_CHIPS: usize = 260;

/// Slowest and fastest candidate spin, radians per second.
const SPIN: (f32, f32) = (0.015, 0.06);

const PANEL_TEXT: Color = Color::srgb(0.73, 1.0, 0.79);
const PANEL_EDGE: Color = Color::srgb(0.21, 1.0, 0.47);

fn main() -> AppExit {
    let cli = Cli::parse();
    if cli.verify {
        rock::audit();
        return AppExit::Success;
    }
    if cli.measure {
        rock::measure();
        return AppExit::Success;
    }
    let mut app = AppBuilder::new().with_game_plugins(field_plugin).build();
    #[cfg(feature = "debug")]
    capture::add(&mut app);
    app.run()
}

fn field_plugin(app: &mut App) {
    app.init_resource::<PendingHits>()
        .init_resource::<Readout>()
        .add_observer(record_surface_impact)
        .add_observer(record_impact_damage)
        .add_observer(unlimited_ammo)
        .add_systems(
            OnEnter(GameAssetsStates::Loaded),
            (load_scene, spawn_field, spawn_panel),
        )
        .add_systems(
            Update,
            (aim, keys, land_hits, write_meshes, fly_chips, show_panel)
                .chain()
                .run_if(resource_exists::<Field>),
        );
}

/// One candidate rock. The body is the authority; the mesh asset is its
/// drawn copy, written in place.
#[derive(Component)]
struct CandidateRock {
    body: Body,
    mesh: Handle<Mesh>,
    /// The seeded spawn orientation. The autopilot restores it before its
    /// frames so two runs draw the same pixels.
    #[cfg_attr(
        not(feature = "debug"),
        expect(dead_code, reason = "only the debug autopilot restores poses")
    )]
    pose: Quat,
    spin: Vec3,
    damage: f32,
    hits: u32,
    hull_only: u32,
    last_write: f32,
}

#[derive(Resource)]
struct Field {
    #[cfg_attr(
        not(feature = "debug"),
        expect(
            dead_code,
            reason = "only the debug autopilot addresses rocks by index"
        )
    )]
    rocks: Vec<Entity>,
    chip_mesh: Handle<Mesh>,
    chip_materials: [Handle<StandardMaterial>; 4],
    spinning: bool,
}

/// A hit waits here between the two observers and the frame that lands it.
#[derive(Resource, Default)]
struct PendingHits(Vec<PendingHit>);

struct PendingHit {
    rock: Entity,
    source: Option<Entity>,
    /// Body frame, at the physics pose the sweep used.
    at: Vec3,
    /// A round's unit course in the body frame. `None` for a blast, which
    /// has no course: it pushes in from where it went off.
    course: Option<Vec3>,
    kind: DamageType,
    /// From the `HealthApplyDamage` that `apply_damage` triggers right after
    /// the `SurfaceImpact`.
    amount: Option<f32>,
}

#[derive(Resource, Default)]
struct Readout {
    aimed: Option<Aimed>,
    landed: u32,
    hull_only: u32,
    current_hits: u32,
    mesh_writes: u32,
    faces_written: usize,
    last_save: Option<SaveReport>,
}

#[derive(Clone, Copy)]
struct Aimed {
    entity: Entity,
    point: Vec3,
    course: Vec3,
}

#[derive(Clone, Copy, Default, Debug)]
struct SaveReport {
    rocks: usize,
    stamps: usize,
    bytes: usize,
}

#[derive(Component)]
struct Chip {
    velocity: Vec3,
    spin: Vec3,
    age: f32,
    life: f32,
    size: f32,
}

#[derive(Component)]
struct PanelText;

fn field_seed(index: usize) -> u32 {
    asteroid_seed_from_id(&format!("candidate_field/{index}"))
}

fn load_scene(
    mut commands: Commands,
    game_assets: Res<GameAssets>,
    ships: Res<GameShipDesigns>,
    mut juice: ResMut<JuiceSettings>,
) {
    // Task 20261215-121606: the juice burst lands on the struck collider's
    // origin. This example throws its own at the contact instead.
    juice.sparks.impact_count = 0;

    let fire = vec![MouseButton::Left.into()];
    let player = EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: PLAYER_ID.to_string(),
            name: "Interceptor".to_string(),
            position: Meters3::from_engine(Vec3::ZERO),
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
            controller: SpaceshipController::Player(PlayerControllerConfig {
                input_mapping: BTreeMap::from([
                    ("pdc_port".to_string(), fire.clone()),
                    ("pdc_starboard".to_string(), fire),
                ]),
                docked_at: None,
            }),
            design: ShipDesignSource::Inline(kit::catalog_ship(&ships, "base/interceptor")),
            ..default()
        }),
    });
    let current = CURRENT_ROW.iter().map(|&(kind, position)| {
        EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
            base: BaseScenarioObjectConfig {
                id: format!("current_{kind}"),
                name: format!("Current {kind}"),
                position: Meters3::from_engine(position),
                rotation: Quat::IDENTITY,
            },
            kind: ScenarioObjectKind::Asteroid(AsteroidConfig {
                design: AsteroidDesignId(format!("base/{kind}")),
                radius: Meters::from_engine(CURRENT_RADIUS),
                texture: game_assets.asteroid_texture.clone().into(),
                kind: kind.into(),
                destroy_sound: None,
                initial_velocity: MetersPerSecond3::ZERO,
                lock_signature: None,
                seed: None,
            }),
        })
    });
    let centre = Vec3::new(30.0, 0.0, -130.0);
    commands.trigger(LoadScenario::strict(ScenarioConfig {
        description: "Fly and shoot a candidate asteroid field".to_string(),
        events: vec![ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnStart,
            once: None,
            filters: vec![],
            actions: [
                vec![player],
                current.collect(),
                ThreePointRig::around("field", Meters3::from_engine(centre), 8.0).actions(),
            ]
            .concat(),
        }],
        ..ScenarioConfig::new(
            "asteroid_surface_craters".to_string(),
            "Asteroid Surface Candidate".to_string(),
            game_assets.cubemap.clone().into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    }));
}

fn spawn_field(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let surfaces = RockType::ALL.map(|rock| materials.add(rock.material()));
    let chip_materials = RockType::ALL.map(|rock| materials.add(rock.chip_material()));

    let mut placed: Vec<(Vec3, f32)> = Vec::new();
    let mut rocks = Vec::new();
    for (index, &(centre, radius, rock)) in FIELD.iter().enumerate() {
        let seed = field_seed(index);
        let mut body = Body::new(Recipe { seed, rock, radius });
        let reach = body.reach();
        for &(other, other_reach) in &placed {
            assert!(
                centre.distance(other) > reach + other_reach + 2.0,
                "candidate {index} at {centre} overlaps a rock at {other}: move it in FIELD"
            );
        }
        placed.push((centre, reach));

        let hull = Collider::convex_hull(&body.hull_points())
            .unwrap_or_else(|| panic!("candidate {index} has no convex hull"));
        let mesh = meshes.add(body.mesh());
        let mut stream = SeedStream::new(seed ^ 0x0071_5e57);
        let pose = Quat::from_scaled_axis(
            unit_sphere_point(stream.next_u32()) * stream.unit() * std::f32::consts::TAU,
        );
        let spin =
            unit_sphere_point(stream.next_u32()) * (SPIN.0 + (SPIN.1 - SPIN.0) * stream.unit());
        let entity = commands
            .spawn((
                Name::new(format!("Candidate {} {index}", rock.label())),
                CandidateRock {
                    body,
                    mesh: mesh.clone(),
                    pose,
                    spin,
                    damage: 0.0,
                    hits: 0,
                    hull_only: 0,
                    last_write: 0.0,
                },
                Mesh3d(mesh),
                MeshMaterial3d(surfaces[rock.index()].clone()),
                Transform::from_translation(centre).with_rotation(pose),
                RigidBody::Kinematic,
                AngularVelocity(spin),
                TransformInterpolation,
                hull,
                ImpactSurface::Rock,
            ))
            .id();
        rocks.push(entity);
    }
    for &(_, position) in &CURRENT_ROW {
        for &(centre, reach) in &placed {
            assert!(
                position.distance(centre)
                    > reach + CURRENT_RADIUS * ASTEROID_GEOMETRIC_FACTOR_MAX + 2.0,
                "a current game rock at {position} overlaps a candidate at {centre}"
            );
        }
    }

    commands.insert_resource(Field {
        rocks,
        chip_mesh: meshes.add(Tetrahedron::default()),
        chip_materials,
        spinning: true,
    });
}

fn spawn_panel(mut commands: Commands) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(12.0),
                left: Val::Px(12.0),
                padding: UiRect::all(Val::Px(10.0)),
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.01, 0.05, 0.03, 0.82)),
            BorderColor::all(PANEL_EDGE),
        ))
        .with_children(|panel| {
            panel.spawn((
                PanelText,
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
                TextColor(PANEL_TEXT),
            ));
        });
}

/// Queue a hit on a candidate rock, in its body frame, while the round that
/// made it still exists.
fn record_surface_impact(
    impact: On<SurfaceImpact>,
    rocks: Query<(&Position, &Rotation), With<CandidateRock>>,
    game_rocks: Query<&ChildOf, With<DamageMarks>>,
    asteroids: Query<(), With<AsteroidMarker>>,
    rounds: Query<&RoundVelocity>,
    mut pending: ResMut<PendingHits>,
    mut readout: ResMut<Readout>,
    mut commands: Commands,
) {
    if let Ok((position, rotation)) = rocks.get(impact.entity) {
        let to_body = rotation.0.inverse();
        pending.0.push(PendingHit {
            rock: impact.entity,
            source: impact.source,
            at: to_body * (impact.at - position.0),
            course: impact
                .source
                .and_then(|round| rounds.get(round).ok())
                .map(|velocity| (to_body * velocity.0).normalize()),
            kind: impact.kind,
            amount: None,
        });
        return;
    }
    // The current game rocks keep the game's carve; only their sparks move
    // to the contact, so the before picture is not judged on the bug.
    if game_rocks
        .get(impact.entity)
        .is_ok_and(|parent| asteroids.contains(parent.0))
    {
        readout.current_hits += 1;
        commands.trigger(ImpactSparks {
            at: impact.at,
            count: SPARKS_PER_ROUND,
            force: 1.0,
        });
    }
}

fn record_impact_damage(damage: On<HealthApplyDamage>, mut pending: ResMut<PendingHits>) {
    if damage.entity != damage.original_event_target() {
        return;
    }
    if let Some(hit) = pending.0.iter_mut().rev().find(|hit| {
        hit.rock == damage.entity && hit.source == damage.source && hit.amount.is_none()
    }) {
        hit.amount = Some(damage.amount);
    }
}

/// The rock under the screen centre, for the readout and the demo charge.
fn aim(
    camera: Query<&GlobalTransform, With<ScenarioCameraMarker>>,
    spatial: SpatialQuery,
    rocks: Query<(), With<CandidateRock>>,
    game_rocks: Query<(), With<DamageMarks>>,
    mut readout: ResMut<Readout>,
) {
    // Before the scenario spawns its camera there is nothing to aim from.
    let Ok(camera) = camera.single() else {
        readout.aimed = None;
        return;
    };
    let course = camera.forward();
    readout.aimed = spatial
        .cast_ray_predicate(
            camera.translation(),
            course,
            4000.0,
            true,
            &SpatialQueryFilter::default(),
            &|entity| rocks.contains(entity) || game_rocks.contains(entity),
        )
        .map(|hit| Aimed {
            entity: hit.entity,
            point: camera.translation() + *course * hit.distance,
            course: *course,
        });
}

fn keys(
    keys: Res<ButtonInput<KeyCode>>,
    mut field: ResMut<Field>,
    mut readout: ResMut<Readout>,
    mut rocks: Query<(&mut CandidateRock, &mut AngularVelocity)>,
    mut commands: Commands,
) {
    if keys.just_pressed(KeyCode::KeyK) {
        if let Some(aimed) = readout.aimed {
            demo_charge(
                &mut commands,
                aimed.entity,
                aimed.point - aimed.course * CHARGE_STANDOFF,
            );
        }
    }
    if keys.just_pressed(KeyCode::KeyL) {
        commands.queue(|world: &mut World| {
            let report = save_check(world);
            world.resource_mut::<Readout>().last_save = Some(report);
        });
    }
    if keys.just_pressed(KeyCode::KeyN) {
        for (mut rock, _) in &mut rocks {
            rock.body.clear();
            rock.damage = 0.0;
            rock.hits = 0;
            rock.hull_only = 0;
        }
        readout.last_save = None;
    }
    if keys.just_pressed(KeyCode::KeyP) {
        field.spinning = !field.spinning;
        for (rock, mut velocity) in &mut rocks {
            velocity.0 = if field.spinning {
                rock.spin
            } else {
                Vec3::ZERO
            };
        }
    }
}

/// This is a range: a magazine is stripped as it is installed, through the
/// same operation as the `ammo <ship> infinite` cheat, so a held burst never
/// runs dry halfway through a crater.
fn unlimited_ammo(add: On<Add<SectionAmmo>>, mut commands: Commands) {
    let section = add.entity;
    commands.queue(move |world: &mut World| {
        apply_infinite_ammo(world, section, true);
    });
}

/// One explosive hit at `at`, through the game's own `apply_damage`, so the
/// candidate and the current carve both get it.
///
/// Not a `nova_blast`: the blast pressure pass measures falloff to the struck
/// collider's centre (`nova_gameplay` damage.rs `collider_center`), so a 40 m
/// charge on the skin of a 140 m rock deals nothing. That is a game finding
/// recorded in the design file, not something this example works around.
fn demo_charge(commands: &mut Commands, target: Entity, at: Vec3) {
    apply_damage(
        commands,
        target,
        None,
        CHARGE_DAMAGE,
        DamageType::Explosive,
        Some(at.into()),
    );
}

/// Turn queued hits into stamps, sparks and chips.
fn land_hits(
    field: Res<Field>,
    mut pending: ResMut<PendingHits>,
    mut readout: ResMut<Readout>,
    mut rocks: Query<(&Position, &Rotation, &mut CandidateRock)>,
    chips: Query<(), With<Chip>>,
    mut commands: Commands,
) {
    let mut chips_alive = chips.iter().count();
    for hit in pending.0.drain(..) {
        let amount = hit.amount.unwrap_or_else(|| {
            panic!(
                "a SurfaceImpact on {:?} arrived without its HealthApplyDamage",
                hit.rock
            )
        });
        let Ok((position, rotation, mut rock)) = rocks.get_mut(hit.rock) else {
            panic!(
                "candidate rock {:?} was despawned with a hit queued",
                hit.rock
            );
        };
        let to_world = |p: Vec3| position.0 + rotation.0 * p;
        let (origin, course) = match hit.course {
            Some(course) => (hit.at - course * (RAY_BACKOFF + rock.body.edge()), course),
            None => (hit.at, -hit.at.normalize()),
        };
        rock.damage += amount;
        rock.hits += 1;
        // The edge of a blast can reach a rock with no pressure left: no
        // crater, and nothing to throw.
        if amount <= 0.0 {
            continue;
        }
        let charge = hit.kind == DamageType::Explosive;
        let Some(contact) = rock.body.impact(origin, course, amount) else {
            rock.hull_only += 1;
            readout.hull_only += 1;
            commands.trigger(ImpactSparks {
                at: to_world(hit.at),
                count: SPARKS_PER_ROUND,
                force: 1.0,
            });
            continue;
        };
        readout.landed += 1;
        let at = to_world(contact.point);
        let normal = rotation.0 * contact.normal;
        commands.trigger(ImpactSparks {
            at,
            count: if charge {
                SPARKS_PER_CHARGE
            } else {
                SPARKS_PER_ROUND
            },
            force: if charge { 1.6 } else { 1.0 },
        });
        let count = if charge {
            CHIPS_PER_CHARGE
        } else {
            CHIPS_PER_ROUND
        };
        let mut stream = SeedStream::new(readout.landed.wrapping_mul(0x2545_f491));
        let material = field.chip_materials[rock.body.recipe().rock.index()].clone();
        for _ in 0..count {
            if chips_alive >= MAX_CHIPS {
                break;
            }
            chips_alive += 1;
            let spray = (normal + unit_sphere_point(stream.next_u32()) * 0.75).normalize();
            let size = (0.12 + 0.22 * stream.unit()) * if charge { 1.8 } else { 1.0 };
            commands.spawn((
                Name::new("Rock chip"),
                Chip {
                    velocity: spray * (3.0 + 9.0 * stream.unit()) * if charge { 1.5 } else { 1.0 },
                    spin: unit_sphere_point(stream.next_u32()) * (2.0 + 6.0 * stream.unit()),
                    age: 0.0,
                    life: 0.6 + 0.8 * stream.unit(),
                    size,
                },
                Mesh3d(field.chip_mesh.clone()),
                MeshMaterial3d(material.clone()),
                Transform::from_translation(at + normal * 0.1)
                    .with_rotation(Quat::from_scaled_axis(
                        unit_sphere_point(stream.next_u32()) * 3.0,
                    ))
                    .with_scale(Vec3::splat(size)),
            ));
        }
    }
}

/// Write each rock's changed faces into its mesh asset, at most once per
/// [`MESH_WRITE_INTERVAL`]. No asset is created after spawn.
fn write_meshes(
    time: Res<Time>,
    mut rocks: Query<&mut CandidateRock>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut readout: ResMut<Readout>,
) {
    let now = time.elapsed_secs();
    for mut rock in &mut rocks {
        let rock = &mut *rock;
        if !(rock.body.is_stale() || rock.body.has_dirty_faces())
            || now - rock.last_write < MESH_WRITE_INTERVAL
        {
            continue;
        }
        rock.body.rebuild();
        let mut mesh = meshes
            .get_mut(rock.mesh.id())
            .expect("a candidate rock's mesh lives as long as the rock");
        readout.faces_written += rock.body.write_mesh(&mut mesh);
        readout.mesh_writes += 1;
        rock.last_write = now;
    }
}

fn fly_chips(
    time: Res<Time>,
    mut chips: Query<(Entity, &mut Transform, &mut Chip)>,
    mut commands: Commands,
) {
    let dt = time.delta_secs();
    for (entity, mut transform, mut chip) in &mut chips {
        chip.age += dt;
        if chip.age >= chip.life {
            commands.entity(entity).despawn();
            continue;
        }
        transform.translation += chip.velocity * dt;
        transform.rotate(Quat::from_scaled_axis(chip.spin * dt));
        let fade = ((chip.life - chip.age) / (0.3 * chip.life)).min(1.0);
        transform.scale = Vec3::splat(chip.size * fade);
    }
}

fn show_panel(
    readout: Res<Readout>,
    rocks: Query<&CandidateRock>,
    game_rocks: Query<&ChildOf, With<DamageMarks>>,
    chips: Query<(), With<Chip>>,
    mut text: Query<&mut Text, With<PanelText>>,
) {
    let Ok(mut text) = text.single_mut() else {
        return;
    };
    let mut lines = vec![
        "CANDIDATE ASTEROID SURFACE".to_string(),
        "flat palette per face  /  vertex craters  /  no texture".to_string(),
        "RMB raise weapons   LMB fire PDC   K demo charge at centre".to_string(),
        "L save + rebuild check   N clear damage   P spin on/off".to_string(),
        String::new(),
    ];
    match readout.aimed {
        Some(aimed) => match rocks.get(aimed.entity) {
            Ok(rock) => {
                let recipe = rock.body.recipe();
                lines.push(format!(
                    "aim  {}  seed {:08X}  r {:.0} m  {} tris  facet {:.1} m",
                    recipe.rock.label(),
                    recipe.seed,
                    Meters::from_engine(recipe.radius).get(),
                    rock.body.triangles(),
                    Meters::from_engine(rock.body.edge()).get(),
                ));
                lines.push(format!(
                    "     craters {}/{}  hits {}  hull-only {}  damage {:.0}  save {} B",
                    rock.body.stamps().len(),
                    rock::MAX_STAMPS,
                    rock.hits,
                    rock.hull_only,
                    rock.damage,
                    rock.body.encode().len(),
                ));
            }
            Err(_) if game_rocks.contains(aimed.entity) => {
                lines.push("aim  CURRENT GAME ROCK  (photo texture, voxel carve)".to_string());
                lines.push(String::new());
            }
            Err(_) => lines.extend([String::new(), String::new()]),
        },
        None => lines.extend(["aim  -".to_string(), String::new()]),
    }
    lines.push(format!(
        "landed {}  hull-only {}  current-rock hits {}",
        readout.landed, readout.hull_only, readout.current_hits
    ));
    lines.push(format!(
        "mesh writes {}  faces written {}  chips {}",
        readout.mesh_writes,
        readout.faces_written,
        chips.iter().count()
    ));
    lines.push(match readout.last_save {
        Some(save) => format!(
            "save check  {} rocks  {} craters  {} B  rebuild identical",
            save.rocks, save.stamps, save.bytes
        ),
        None => "save check  press L".to_string(),
    });
    let joined = lines.join("\n");
    if text.0 != joined {
        text.0 = joined;
    }
}

/// Encode every candidate rock, decode it into a fresh body, and require the
/// rebuild to match the live surface bit for bit. The live game continues
/// from the decoded bodies, as it would after a load.
fn save_check(world: &mut World) -> SaveReport {
    let mut report = SaveReport::default();
    let mut query = world.query::<&mut CandidateRock>();
    for mut rock in query.iter_mut(world) {
        rock.body.rebuild();
        let bytes = rock.body.encode();
        let loaded = Body::decode(&bytes)
            .unwrap_or_else(|error| panic!("own save failed to decode: {error}"));
        assert_eq!(
            loaded.digest(),
            rock.body.digest(),
            "seed {:08X}: the rebuilt rock differs from the live one",
            rock.body.recipe().seed
        );
        report.rocks += 1;
        report.stamps += loaded.stamps().len();
        report.bytes += bytes.len();
        rock.body = loaded;
    }
    info!(
        "asteroid_surface_craters: save check {} rocks, {} craters, {} bytes, rebuild identical",
        report.rocks, report.stamps, report.bytes
    );
    report
}
