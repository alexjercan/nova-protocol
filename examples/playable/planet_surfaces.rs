//! Fly the interceptor past six Chunky Facet planet candidates.
//!
//! Five prototype worlds compare against the production version in place.
//! The report records the original comparison, before the production port.
//! Seed, radius, light, ship and camera match. The visual-only meshes share the
//! scenario planet's gravity well, sphere collider, lock signature and radar.
//! Gas has no current visual equivalent and never switches to the hidden
//! Greenhouse fixture used for flight, collision and targeting. Design and evidence:
//! `tasks/20261215-154624/planet-surface-prototype.html`.
//!
//! - Port: an ocean world (temperate, 900 m, seed 7, the menu world's
//!   recipe) with water, coasts, mountains and a thin atmosphere.
//! - Ahead: a volcanic world (700 m) with lava lakes and channels.
//! - Starboard: a barren airless world (600 m, the tutorial range planetoid's
//!   seed) with terraced highlands and seeded craters.
//! - Beyond the starting trio: glacial ice, arid dunes and mesas, and a gas
//!   giant with cloud belts and storms.
//!
//! The candidate stays inside the game's relief band, so every vertex is
//! inside the sphere collider (`1 + relief`). Valleys and sea floors sit
//! under the collider: a ship stops at the sphere, never at the ground. That
//! is the game's own rule for planets today; nothing here is solid.
//!
//! Controls are the game's flight controls (lock a world with the radar,
//! `O` to orbit it), plus:
//! - T: current game surface / candidate surface.
//! - Y: atmosphere on/off. U: craters on/off. I: liquids on/off.
//! - M: seed A / seed B (both surfaces rebuild at the new seed).
//! - P: prototype liquid motion on/off.
//! - 1 through 6: select Ocean, Volcanic, Barren, Ice, Arid or Gas and jump
//!   to its standoff: at rest, three radii out, on the lit three-quarter side.
//!
//! ```text
//! cargo run --example planet_surfaces
//! cargo run --example planet_surfaces -- --verify
//! cargo run --example planet_surfaces -- --measure
//! NOVA_AUTOPILOT=1 NOVA_AUTOPILOT_DEADLINE=240 NOVA_CAPTURE=1 cargo run --example planet_surfaces --features debug
//! ```

#[cfg(feature = "debug")]
#[path = "planet_surfaces/capture.rs"]
mod capture;
#[path = "planet_surfaces/gas.rs"]
mod gas;
#[path = "../screenshots/shared/kit.rs"]
mod kit;
#[path = "planet_surfaces/materials.rs"]
mod materials;
#[path = "planet_surfaces/terrain.rs"]
mod terrain;

use avian3d::prelude::{AngularVelocity, LinearVelocity, Position, Rotation};
use bevy::{light::NotShadowCaster, prelude::*};
use clap::Parser;
use materials::{AtmosphereMaterial, LiquidMaterial};
use nova_protocol::prelude::*;
use terrain::{BodyType, Field, Options, Recipe, Stats};

#[derive(Parser)]
#[command(name = "planet_surfaces")]
#[command(about = "Fly past six planet candidates and compare five with the current game", long_about = None)]
struct Cli {
    /// Run the headless determinism and bounds audit, then exit.
    #[arg(long)]
    verify: bool,
    /// Measure candidate mesh builds against named CPU references, then exit.
    #[arg(long)]
    measure: bool,
}

const PLAYER_ID: &str = "player";

/// One representative world.
pub struct BodySpec {
    pub id: &'static str,
    pub body: BodyType,
    pub seed: u32,
    /// The alternate seed the `M` key and the audit use.
    pub alternate: u32,
    pub radius: Meters,
    /// Centre, meters. The ship spawns at the origin facing -Z.
    pub centre: Vec3,
}

pub const BODIES: [BodySpec; 6] = [
    BodySpec {
        id: "ocean",
        body: BodyType::Ocean,
        // The main menu's temperate world.
        seed: 7,
        alternate: 8,
        radius: Meters(900.0),
        centre: Vec3::new(-5200.0, 300.0, -6500.0),
    },
    BodySpec {
        id: "volcanic",
        body: BodyType::Volcanic,
        seed: 7,
        alternate: 8,
        radius: Meters(700.0),
        centre: Vec3::new(0.0, -400.0, -10500.0),
    },
    BodySpec {
        id: "barren",
        body: BodyType::Barren,
        // The tutorial range planetoid's seed and radius.
        seed: 20_260_815,
        alternate: 20_260_816,
        radius: Meters(600.0),
        centre: Vec3::new(5200.0, 200.0, -6500.0),
    },
    BodySpec {
        id: "ice",
        body: BodyType::Ice,
        seed: 31,
        alternate: 32,
        radius: Meters(800.0),
        centre: Vec3::new(-14400.0, 400.0, -3500.0),
    },
    BodySpec {
        id: "arid",
        body: BodyType::Arid,
        seed: 19,
        alternate: 20,
        radius: Meters(850.0),
        centre: Vec3::new(14300.0, -500.0, -2500.0),
    },
    BodySpec {
        id: "gas",
        body: BodyType::Gas,
        seed: 53,
        alternate: 54,
        radius: Meters(1100.0),
        centre: Vec3::new(0.0, 700.0, 16200.0),
    },
];

const BODY_KEYS: [KeyCode; BODIES.len()] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
];

impl BodySpec {
    pub fn recipe(&self, alternate: bool) -> Recipe {
        Recipe {
            body: self.body,
            seed: if alternate { self.alternate } else { self.seed },
            radius: self.radius,
        }
    }

    /// The well a generated planetoid of this size gets
    /// (`nova_world_base` `planetoid_mass`): a sphere of influence of 3.5
    /// outer radii.
    fn mass(&self) -> f32 {
        let body_radius = self.recipe(false).config(1.0).body_radius();
        let soi = 3.5 * body_radius.to_engine();
        GravitySettings::default().soi_cutoff_accel * soi * soi
    }

    fn config(&self, alternate: bool) -> PlanetConfig {
        self.recipe(alternate).config(self.mass())
    }

    /// The matched standoff: three mean radii out on the lit three-quarter
    /// side, engine units.
    pub fn standoff(&self) -> Vec3 {
        let centre = self.centre / 10.0;
        centre + standoff_direction() * self.radius.to_engine() * 3.0
    }
}

/// From the planet toward the matched viewpoint: about 50 degrees off the
/// key light, so the frame holds the lit face, the terminator and both limbs.
pub fn standoff_direction() -> Vec3 {
    Vec3::new(0.15, 0.35, 1.0).normalize()
}

/// Keep the approved light rig aimed at the original trio, meters.
const SCENE_CENTRE: Vec3 = Vec3::new(0.0, 0.0, -7800.0);

/// Atmosphere shell top above the highest terrain, as a fraction of the mean
/// radius.
const ATMOSPHERE_HEIGHT: f32 = 0.035;

const PANEL_TEXT: Color = Color::srgb(0.73, 1.0, 0.79);
const PANEL_EDGE: Color = Color::srgb(0.21, 1.0, 0.47);
/// The panel text is rebuilt at most this often, seconds.
const PANEL_INTERVAL: f32 = 0.25;

fn main() -> AppExit {
    let cli = Cli::parse();
    let audit_set: Vec<(Recipe, u32)> = BODIES
        .iter()
        .map(|spec| (spec.recipe(false), spec.alternate))
        .collect();
    if cli.verify {
        terrain::audit(&audit_set);
        return AppExit::Success;
    }
    if cli.measure {
        terrain::measure(&audit_set);
        return AppExit::Success;
    }
    let mut app = AppBuilder::new().with_game_plugins(planets_plugin).build();
    #[cfg(feature = "debug")]
    capture::add(&mut app);
    app.run()
}

fn planets_plugin(app: &mut App) {
    materials::add(app);
    app.init_resource::<Toggles>()
        .init_resource::<PanelClock>()
        .init_resource::<SelectedBody>()
        .add_systems(
            OnEnter(GameAssetsStates::Loaded),
            (load_scene, build_candidates, spawn_panel),
        )
        .add_systems(
            Update,
            (
                attach_candidates.run_if(resource_exists::<Pending>),
                (keys, show_panel).chain().run_if(resource_exists::<Worlds>),
            ),
        );
}

/// What the keys have switched.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Toggles {
    pub candidate: bool,
    pub atmosphere: bool,
    pub craters: bool,
    pub liquids: bool,
    pub alternate: bool,
    pub moving: bool,
}

impl Default for Toggles {
    fn default() -> Self {
        Self {
            candidate: true,
            atmosphere: true,
            craters: true,
            liquids: true,
            alternate: false,
            moving: true,
        }
    }
}

#[derive(Resource, Default)]
struct PanelClock(f32);

#[derive(Resource, Default, PartialEq, Eq)]
struct SelectedBody(usize);

fn select_body(world: &mut World, index: usize) {
    world
        .resource_mut::<SelectedBody>()
        .set_if_neq(SelectedBody(index));
}

/// The candidate assets, built before the planets exist.
#[derive(Resource)]
struct Pending(Vec<WorldAssets>);

/// One world's candidate assets. Each handle is written in place on a seed
/// swap, so no asset is created after load.
struct WorldAssets {
    land: Handle<Mesh>,
    /// The barren world's crater-free land, for the matched `U` frame.
    bare: Option<Handle<Mesh>>,
    liquid: Option<(Handle<Mesh>, Handle<LiquidMaterial>)>,
    atmosphere: Option<(Handle<Mesh>, Handle<AtmosphereMaterial>)>,
    stats: Stats,
    level: Option<f32>,
    relief: f32,
}

/// The live worlds.
#[derive(Resource)]
pub struct Worlds {
    pub entries: Vec<Entry>,
}

pub struct Entry {
    pub spec: &'static BodySpec,
    pub root: Entity,
    /// The game's render child: production mesh, material and collider.
    pub current: Entity,
    pub candidate: Entity,
    pub liquid: Option<Entity>,
    pub atmosphere: Option<Entity>,
    assets: WorldAssets,
}

impl Entry {
    pub fn stats(&self) -> Stats {
        self.assets.stats
    }
}

fn load_scene(mut commands: Commands, game_assets: Res<GameAssets>, ships: Res<GameShipDesigns>) {
    let player = EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: PLAYER_ID.to_string(),
            name: "Interceptor".to_string(),
            position: Meters3::from_engine(Vec3::ZERO),
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
            controller: SpaceshipController::Player(PlayerControllerConfig::default()),
            design: ShipDesignSource::Inline(kit::catalog_ship(&ships, "base/interceptor")),
            ..default()
        }),
    });
    let planets = BODIES.iter().map(|spec| {
        EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
            base: BaseScenarioObjectConfig {
                id: spec.id.to_string(),
                name: spec.body.label().to_string(),
                position: Meters3(spec.centre),
                rotation: Quat::IDENTITY,
            },
            kind: ScenarioObjectKind::Planet(spec.config(false)),
        })
    });
    commands.trigger(LoadScenario::strict(ScenarioConfig {
        description: "Fly past six candidate planets".to_string(),
        events: vec![ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnStart,
            once: None,
            filters: vec![],
            actions: [
                vec![player],
                planets.collect(),
                ThreePointRig::around("planets", Meters3(SCENE_CENTRE), 8.0).actions(),
            ]
            .concat(),
        }],
        ..ScenarioConfig::new(
            "planet_surfaces".to_string(),
            "Planet Surface Candidate".to_string(),
            game_assets.cubemap.clone().into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    }));
}

/// Build every candidate mesh once, at seed A, before the planets spawn.
fn build_candidates(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut liquids: ResMut<Assets<LiquidMaterial>>,
    mut airs: ResMut<Assets<AtmosphereMaterial>>,
    toggles: Res<Toggles>,
) {
    let mut pending = Vec::new();
    for spec in &BODIES {
        let recipe = spec.recipe(false);
        let field = Field::new(recipe, Options { craters: true });
        let built = field.build();
        let centre = spec.centre / 10.0;
        let radius = spec.radius.to_engine();
        let bare = (spec.body == BodyType::Barren)
            .then(|| meshes.add(Field::new(recipe, Options { craters: false }).build().land));
        let liquid = built.liquid.map(|(kind, mesh)| {
            (
                meshes.add(mesh),
                liquids.add(materials::liquid(kind, centre, radius, toggles.moving)),
            )
        });
        let atmosphere = spec.body.has_atmosphere().then(|| {
            let ground = field.level_radius().unwrap_or(1.0) * radius;
            let top = (1.0 + field.relief() + ATMOSPHERE_HEIGHT) * radius;
            (
                meshes.add(Sphere::new(1.0).mesh().ico(6).expect("ico 6 is in range")),
                airs.add(materials::atmosphere(centre, ground, top)),
            )
        });
        pending.push(WorldAssets {
            land: meshes.add(built.land),
            bare,
            liquid,
            atmosphere,
            stats: built.stats,
            level: field.level_radius(),
            relief: field.relief(),
        });
    }
    commands.insert_resource(Pending(pending));
}

/// Hang each candidate on its planet's root once the scenario has spawned
/// it and the game's render child carries its mesh.
fn attach_candidates(
    mut commands: Commands,
    mut pending: ResMut<Pending>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    planets: Query<(Entity, &EntityId, &Children), With<PlanetMarker>>,
    render_children: Query<(), (With<PlanetRenderBody>, With<Mesh3d>)>,
    toggles: Res<Toggles>,
) {
    let mut found = Vec::new();
    for spec in &BODIES {
        let Some((root, children)) = planets
            .iter()
            .find(|(_, id, _)| id.0 == spec.id)
            .map(|(root, _, children)| (root, children))
        else {
            return;
        };
        let Some(current) = children
            .iter()
            .find(|&child| render_children.contains(child))
        else {
            return;
        };
        found.push((spec, root, current));
    }
    // One shared land material: every colour is in the vertices.
    let land_material = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.9,
        reflectance: 0.3,
        ..default()
    });
    let mut entries: Vec<Entry> = Vec::new();
    for ((spec, root, current), assets) in found.into_iter().zip(pending.0.drain(..)) {
        let radius = spec.radius.to_engine();
        let shown = visibility(toggles.candidate || !spec.body.has_comparison());
        let candidate = commands
            .spawn((
                Name::new(format!("Candidate visual {}", spec.id)),
                Mesh3d(assets.land.clone()),
                MeshMaterial3d(land_material.clone()),
                Transform::from_scale(Vec3::splat(radius)),
                shown,
                ChildOf(root),
            ))
            .id();
        let liquid = assets.liquid.as_ref().map(|(mesh, material)| {
            commands
                .spawn((
                    Name::new(format!("Candidate liquid {}", spec.id)),
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(material.clone()),
                    Transform::from_scale(Vec3::splat(radius)),
                    visibility(toggles.candidate && toggles.liquids),
                    ChildOf(root),
                ))
                .id()
        });
        let atmosphere = assets.atmosphere.as_ref().map(|(mesh, material)| {
            let top = (1.0 + assets.relief + ATMOSPHERE_HEIGHT) * radius;
            commands
                .spawn((
                    Name::new(format!("Candidate atmosphere {}", spec.id)),
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(material.clone()),
                    Transform::from_scale(Vec3::splat(top)),
                    visibility(toggles.candidate && toggles.atmosphere),
                    NotShadowCaster,
                    ChildOf(root),
                ))
                .id()
        });
        commands
            .entity(current)
            .insert(visibility(!toggles.candidate && spec.body.has_comparison()));
        entries.push(Entry {
            spec,
            root,
            current,
            candidate,
            liquid,
            atmosphere,
            assets,
        });
    }
    commands.remove_resource::<Pending>();
    commands.insert_resource(Worlds { entries });
}

fn visibility(shown: bool) -> Visibility {
    if shown {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    }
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

#[derive(Component)]
struct PanelText;

fn keys(keys: Res<ButtonInput<KeyCode>>, mut toggles: ResMut<Toggles>, mut commands: Commands) {
    let before = *toggles;
    if keys.just_pressed(KeyCode::KeyT) {
        toggles.candidate = !toggles.candidate;
    }
    if keys.just_pressed(KeyCode::KeyY) {
        toggles.atmosphere = !toggles.atmosphere;
    }
    if keys.just_pressed(KeyCode::KeyU) {
        toggles.craters = !toggles.craters;
    }
    if keys.just_pressed(KeyCode::KeyI) {
        toggles.liquids = !toggles.liquids;
    }
    if keys.just_pressed(KeyCode::KeyP) {
        toggles.moving = !toggles.moving;
    }
    if keys.just_pressed(KeyCode::KeyM) {
        toggles.alternate = !toggles.alternate;
    }
    let after = *toggles;
    if before.alternate != after.alternate {
        commands.queue(move |world: &mut World| reseed(world, after.alternate));
    }
    if before != after {
        commands.queue(move |world: &mut World| apply_toggles(world, after));
    }
    for (index, key) in BODY_KEYS.into_iter().enumerate() {
        if keys.just_pressed(key) {
            commands.queue(move |world: &mut World| jump_to_standoff(world, index));
        }
    }
}

/// Show and hide the candidate parts and the game surface to match the
/// toggles. Cheap and idempotent: only changed values are written.
pub fn apply_toggles(world: &mut World, toggles: Toggles) {
    let Some(worlds) = world.get_resource::<Worlds>() else {
        return;
    };
    let mut writes: Vec<(Entity, Visibility)> = Vec::with_capacity(worlds.entries.len() * 4);
    let mut meshes: Vec<(Entity, Handle<Mesh>)> = Vec::new();
    for entry in &worlds.entries {
        let matched = entry.spec.body.has_comparison();
        writes.push((entry.current, visibility(!toggles.candidate && matched)));
        writes.push((entry.candidate, visibility(toggles.candidate || !matched)));
        if let Some(liquid) = entry.liquid {
            writes.push((liquid, visibility(toggles.candidate && toggles.liquids)));
        }
        if let Some(air) = entry.atmosphere {
            writes.push((air, visibility(toggles.candidate && toggles.atmosphere)));
        }
        if let Some(bare) = &entry.assets.bare {
            let wanted = if toggles.craters {
                entry.assets.land.clone()
            } else {
                bare.clone()
            };
            meshes.push((entry.candidate, wanted));
        }
    }
    let liquid_materials: Vec<Handle<LiquidMaterial>> = worlds
        .entries
        .iter()
        .filter_map(|entry| entry.assets.liquid.as_ref().map(|(_, m)| m.clone()))
        .collect();
    for (entity, wanted) in writes {
        if let Some(mut shown) = world.get_mut::<Visibility>(entity) {
            shown.set_if_neq(wanted);
        }
    }
    for (entity, wanted) in meshes {
        if let Some(mut mesh) = world.get_mut::<Mesh3d>(entity) {
            if mesh.0 != wanted {
                mesh.0 = wanted;
            }
        }
    }
    let motion = materials::motion(toggles.moving);
    let mut assets = world.resource_mut::<Assets<LiquidMaterial>>();
    for handle in liquid_materials {
        let current = assets
            .get(&handle)
            .map(|material| material.extension.liquid.params.y);
        if current.is_some_and(|scale| scale != motion) {
            let mut material = assets
                .get_mut(&handle)
                .expect("a world's liquid material lives as long as the world");
            material.extension.liquid.params.y = motion;
        }
    }
}

/// Rebuild candidates and matched current surfaces into the same handles.
/// The gas proxy and all flight properties stay at their startup values.
pub fn reseed(world: &mut World, alternate: bool) {
    let Some(worlds) = world.remove_resource::<Worlds>() else {
        return;
    };
    let mut worlds = worlds;
    for entry in &mut worlds.entries {
        let spec = entry.spec;
        if spec.body.has_comparison() {
            reseed_current(world, entry.current, spec.config(alternate));
        }

        let recipe = spec.recipe(alternate);
        let built = Field::new(recipe, Options { craters: true }).build();
        world
            .resource_mut::<Assets<Mesh>>()
            .insert(&entry.assets.land, built.land)
            .expect("a live mesh handle is a valid id");
        if let Some(bare) = &entry.assets.bare {
            let land = Field::new(recipe, Options { craters: false }).build().land;
            world
                .resource_mut::<Assets<Mesh>>()
                .insert(bare, land)
                .expect("a live mesh handle is a valid id");
        }
        if let (Some((handle, _)), Some((_, mesh))) = (&entry.assets.liquid, built.liquid) {
            world
                .resource_mut::<Assets<Mesh>>()
                .insert(handle, mesh)
                .expect("a live mesh handle is a valid id");
        }
        entry.assets.stats = built.stats;
    }
    world.insert_resource(worlds);
}

fn reseed_current(world: &mut World, entity: Entity, config: PlanetConfig) {
    let visual = PlanetVisual::build(&config, planet_subdivisions(config.body_radius()));
    let (mesh, material) = {
        let current = world.entity(entity);
        (
            current.get::<Mesh3d>().expect("planet mesh").0.clone(),
            current
                .get::<MeshMaterial3d<PlanetSurfaceMaterial>>()
                .expect("planet material")
                .0
                .clone(),
        )
    };
    world
        .resource_mut::<Assets<Mesh>>()
        .insert(&mesh, visual.mesh)
        .expect("a live mesh handle is a valid id");
    world
        .resource_mut::<Assets<PlanetSurfaceMaterial>>()
        .insert(&material, visual.material)
        .expect("a live material handle is a valid id");
}

/// Put the player ship at a world's matched standoff, at rest, bow and look
/// rig on the planet centre.
pub fn jump_to_standoff(world: &mut World, index: usize) {
    select_body(world, index);
    let spec = &BODIES[index];
    let Some(ship) = world
        .query_filtered::<Entity, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>()
        .iter(world)
        .next()
    else {
        return;
    };
    let at = spec.standoff();
    let forward = (spec.centre / 10.0 - at).normalize();
    let turn = Transform::IDENTITY.looking_to(forward, Vec3::Y).rotation;
    world.entity_mut(ship).insert((
        Position(at),
        Rotation(turn),
        LinearVelocity::ZERO,
        AngularVelocity::ZERO,
    ));
    let rigs: Vec<Entity> = world
        .query_filtered::<Entity, With<PointRotationOutput>>()
        .iter(world)
        .collect();
    for rig in rigs {
        world.entity_mut(rig).insert((
            PointRotation {
                initial_rotation: turn,
            },
            PointRotationOutput(turn),
        ));
    }
}

fn show_panel(
    time: Res<Time>,
    mut clock: ResMut<PanelClock>,
    worlds: Res<Worlds>,
    toggles: Res<Toggles>,
    selected: Res<SelectedBody>,
    camera: Query<&GlobalTransform, With<ScenarioCameraMarker>>,
    mut text: Query<&mut Text, With<PanelText>>,
) {
    clock.0 -= time.delta_secs();
    if clock.0 > 0.0 && !toggles.is_changed() && !selected.is_changed() {
        return;
    }
    clock.0 = PANEL_INTERVAL;
    let Ok(mut text) = text.single_mut() else {
        return;
    };
    let entry = &worlds.entries[selected.0];
    let spec = entry.spec;
    let mut lines = vec![
        "PLANET ART COMPARISON".to_string(),
        "1 Ocean  2 Volcanic  3 Barren  4 Ice  5 Arid  6 Gas".to_string(),
        "Select + jump to standoff   Radar lock + O: orbit".to_string(),
        format!(
            "T {}   Y air {}   U craters {}   I liquids {}   M seed {}   P motion {}",
            if !spec.body.has_comparison() {
                "NO MATCH"
            } else if toggles.candidate {
                "CANDIDATE"
            } else {
                "CURRENT GAME"
            },
            on_off(toggles.atmosphere),
            on_off(toggles.craters),
            on_off(toggles.liquids),
            if toggles.alternate { "B" } else { "A" },
            on_off(toggles.moving),
        ),
        String::new(),
    ];
    if let Ok(camera) = camera.single() {
        let at = camera.translation();
        let s = entry.assets.stats;
        let r = spec.radius.get();
        let distance = Meters::from_engine(at.distance(spec.centre / 10.0)).get();
        lines.push(format!(
            "selected  {}  seed {}  r {:.0} m",
            spec.body.label(),
            spec.recipe(toggles.alternate).seed,
            r
        ));
        let boundary = if spec.body.has_comparison() {
            "collider"
        } else {
            "proxy"
        };
        lines.push(format!(
            "view  {:.0} m over the {boundary}  ({:.0} m from centre)",
            distance - s.collider * r,
            distance
        ));
        if !spec.body.has_comparison() {
            lines.push("Cloud tops only. No solid surface or landing.".to_string());
            lines.push(format!(
                "Example flight/scale proxy: sphere at {:.0} m",
                s.collider * r
            ));
        } else {
            lines.push(format!(
                "candidate  {} faces  facet {:.1} m  surface {:+.0}..{:+.0} m  collider {:+.0} m",
                s.faces,
                s.facet_m,
                (s.radius_min - 1.0) * r,
                (s.radius_max - 1.0) * r,
                (s.collider - 1.0) * r
            ));
            lines.push(match entry.assets.level {
                Some(level) => format!(
                    "liquid {:.1}% of area at {:+.0} m   steep rock {:.1}% of land{}",
                    100.0 * s.liquid_share,
                    (level - 1.0) * r,
                    100.0 * s.steep_share,
                    if spec.body.has_atmosphere() {
                        "   thin atmosphere"
                    } else {
                        "   no air"
                    }
                ),
                None if spec.body == BodyType::Barren => format!(
                    "craters {}   steep rock {:.1}% of land   no air",
                    s.craters,
                    100.0 * s.steep_share
                ),
                None => "Dry relief only; no atmosphere layer in this view".to_string(),
            });
        }
    }
    let joined = lines.join("\n");
    if text.0 != joined {
        text.0 = joined;
    }
}

fn on_off(on: bool) -> &'static str {
    if on {
        "on"
    } else {
        "off"
    }
}
