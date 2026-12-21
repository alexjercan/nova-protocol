//! faction_palettes: the open world's generated hulls in each faction
//! palette, under the looks light on a grey backdrop.
//!
//! One generated hull per role (civilian, industrial, scavenger, armored, left
//! to right) and the wreck of the armored one stand in a row, laid out by the
//! world's own `generate_ship` and `generate_wreck` for one civilization. The
//! open world dresses every hull of a civilization in that civilization's
//! palette; here every hull wears the palette shown, so the same hulls compare
//! across the catalog. The role keeps its tone in each palette: civilian light,
//! industrial matte, scavenger dull, armored dark.
//!
//! What to look at:
//!
//! 1. the hue reads as one faction across the row, and the tone as the role;
//! 2. the civilian hull's keyed greebles (stripe, fin, door, windows, tank)
//!    wear the hull's own top colour; magenta anywhere is a missed tint;
//!
//! ```text
//! nix develop --command cargo run --example faction_palettes --features debug
//! nix develop --command cargo run --example faction_palettes --features debug -- --palette base/indigo
//! ```
//!
//! | key | what it does |
//! | - | - |
//! | ] | the next palette of the catalog |
//! | [ | the previous palette |
//!
//! Under `NOVA_AUTOPILOT=1` a smoke walk shows four palettes, or the comma list
//! in `NOVA_PALETTE_WALK` (for example `base/crimson,base/rust`). For each it waits
//! for the row and every greeble model, checks that every hull wears the
//! palette, that each hull's plates carry the palette's top colour for its
//! role, that the civilian hull's keyed greebles took the tint, and that no
//! mesh is magenta. With `NOVA_CAPTURE=1` it shoots
//! `faction-palette-<name>.png`, `<name>` the id
//! without its namespace. Unset, no walk and no deadline run.
//! The walk ends on a grid: one row per walked palette in the same scene, the
//! first on top. It checks every row and shoots them together as
//! `faction-palette-grid.png`. The `[` `]` keys and the label are off in the
//! grid.

use bevy::{core_pipeline::Skybox, prelude::*};
use clap::Parser;
use nova_gameplay::prelude::CivilizationId;
use nova_protocol::prelude::*;
use nova_wfc::prelude::lint_errors;

/// The world seed of the civilization the row is laid out for.
const WORLD_SEED: u32 = 115;

/// The first hull seed a role's stand tries.
const FIRST_HULL_SEED: u32 = 1;

/// How many hull seeds a role tries before the example fails.
const HULL_SEED_SEARCH: u32 = 32;

/// The advancement steps a role's highest eligible advancement is searched on.
const ADVANCEMENT_STEPS: u32 = 20;

/// Clear space between two neighbouring stands' clearance spheres, in engine
/// units.
const STAND_GAP: f32 = 2.0;

/// Every stand faces the same quarter yaw.
const SHIP_YAW: f32 = -0.5;

/// The rise from one grid row to the next, as a share of the stand pitch:
/// seen from above the bows, a row is about a third of a pitch tall.
const ROW_PITCH_SHARE: f32 = 0.55;

/// The camera's vertical field of view, Bevy's perspective default.
const CAMERA_FOV: f32 = std::f32::consts::FRAC_PI_4;

/// The extra distance on the grid camera: the reach is measured flat, but a
/// long hull near the camera still leaves the frame without it.
const GRID_MARGIN: f32 = 1.15;

/// The aspect of the captured frame.
const CAMERA_ASPECT: f32 = 16.0 / 9.0;

/// The wreck's id and `Name`.
const WRECK_NAME: &str = "armored-wreck";

/// The looks backdrop, linear: a neutral light grey, as in
/// `screenshot_base_fleet --looks`, so a dark hull reads as a silhouette.
const LOOKS_BACKDROP: Color = Color::linear_rgb(0.55, 0.55, 0.55);

/// The looks ambient floor: a face no rig light reaches keeps its plate lines.
const LOOKS_AMBIENT: f32 = 250.0;

#[derive(Parser)]
#[command(name = "faction_palettes")]
#[command(version = "1.0.0")]
#[command(about = "The generated hulls of one civilization in each faction palette", long_about = None)]
struct Cli {
    /// The palette to start on. The civilization's own when not given.
    #[arg(long)]
    palette: Option<String>,
}

/// One stand of the row: its id and `Name`, where it stands, its design and
/// whether it is the wreck.
#[derive(Clone)]
struct Stand {
    name: String,
    position: Vec3,
    design: ShipDesign,
    look: ShipLook,
    wreck: bool,
}

/// The row, laid out once at boot, and where the camera stands.
#[derive(Resource, Clone)]
struct Stage {
    stands: Vec<Stand>,
    light_scale: f32,
    camera_position: Meters3,
    /// The distance between two stands, in engine units.
    pitch: f32,
    /// The largest clearance radius of a stand, in engine units.
    clearance: f32,
}

/// The palette the row wears.
#[derive(Resource, Clone, PartialEq, Eq)]
struct Shown(FactionPaletteDesignId);

/// The palettes of a grid, one row each, top row first.
#[derive(Resource, Clone)]
struct Grid(Vec<FactionPaletteDesignId>);

/// The palettes on stage, one row each: the grid's, or the one shown.
fn rows_on_stage(shown: &Shown, grid: Option<&Grid>) -> Vec<FactionPaletteDesignId> {
    grid.map_or_else(|| vec![shown.0.clone()], |grid| grid.0.clone())
}

/// The id of `stand` in row `palette`; a lone row keeps the bare name.
fn stand_id(stand: &Stand, palette: &FactionPaletteDesignId, rows: usize) -> String {
    if rows == 1 {
        return stand.name.clone();
    }
    let palette = palette.as_str();
    format!(
        "{}-{}",
        stand.name,
        palette.rsplit('/').next().unwrap_or(palette)
    )
}

/// The rise of row `row` of `rows` above the middle, in engine units.
fn row_rise(stage: &Stage, row: usize, rows: usize) -> Vec3 {
    let middle = (rows as f32 - 1.0) * 0.5;
    Vec3::Y * ((middle - row as f32) * stage.pitch * ROW_PITCH_SHARE)
}

/// Where the camera stands to hold `rows` rows: the lone row's eye, moved back
/// along its own line until the rows' height fits the frame too.
fn camera_for_rows(stage: &Stage, rows: usize) -> Meters3 {
    let eye = stage.camera_position.to_engine();
    let half_height = (rows as f32 - 1.0) * 0.5 * stage.pitch * ROW_PITCH_SHARE + stage.clearance;
    let reach = stage
        .stands
        .iter()
        .map(|stand| stand.position.length() + stage.clearance)
        .fold(0.0, f32::max);
    let tan = (CAMERA_FOV * 0.5).tan();
    let needed = (half_height / tan).max(reach / (tan * CAMERA_ASPECT)) * GRID_MARGIN;
    Meters3::from_engine(eye * (needed / eye.length()).max(1.0))
}

/// The label naming the palette shown.
#[derive(Component)]
struct PaletteLabel;

fn main() -> bevy::app::AppExit {
    let cli = Cli::parse();
    let packs = nova_authoring::lint_walk::repo_ship_part_packs(&["base"]);
    let snapshot = ShipPartSnapshot::build(
        &packs,
        &nova_authoring::generation::build_palettes(),
        &nova_authoring::lint_walk::repo_research_tree(&["base"]),
        &nova_gameplay::prelude::GameRecipes::new(nova_authoring::generation::build_recipes()),
    )
    .unwrap_or_else(|faults| {
        panic!(
            "faction_palettes: the base snapshot is refused:\n  {}",
            faults
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n  ")
        )
    });
    let civilization = CivilizationId {
        world_seed: WORLD_SEED,
        node: [0, 0, 0],
    };
    let start = cli.palette.map_or_else(
        || snapshot.palette(civilization).clone(),
        |id| id.as_str().into(),
    );
    let stage = lay_out_the_row(&snapshot, civilization);

    let mut app = AppBuilder::new()
        .with_game_plugins(move |app: &mut App| {
            app.insert_resource(stage.clone());
            app.insert_resource(Shown(start.clone()));
            app.add_systems(OnEnter(GameAssetsStates::Loaded), load_row);
            app.add_systems(
                Update,
                (
                    (
                        change_palette_on_key.run_if(in_state(GameStates::Playing)),
                        reload_on_change.run_if(in_state(GameStates::Playing)),
                        label_the_palette,
                    )
                        .run_if(not(resource_exists::<Grid>)),
                    looks_rig,
                ),
            );
            app.add_observer(stand_the_wreck);
        })
        .build();
    // Nothing flies the row; a still row compares across palettes.
    app.add_systems(Update, freeze_bodies);
    if std::env::var_os("NOVA_AUTOPILOT").is_some() {
        app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
            bevy::ecs::error::panic,
        ));
        app.add_systems(Startup, (force_capture_resolution, hide_dev_overlays));
    }
    app.add_plugins(smoke::script());
    app.run()
}

/// The row of one hull per role and the wreck of the armored one, each at
/// the highest advancement its civilization builds the role at.
///
/// # Panics
///
/// When a role has no eligible advancement, no hull seed of the search range
/// lays out, or the wreck fails.
fn lay_out_the_row(snapshot: &ShipPartSnapshot, civilization: CivilizationId) -> Stage {
    let mut stands = Vec::new();
    let mut clearances = Vec::new();
    let mut armored = None;
    for role in ShipRoleType::ALL {
        let advancement = highest_eligible_advancement(snapshot, role);
        let (request, layout) = first_hull_layout(snapshot, civilization, role, advancement);
        if role == ShipRoleType::Armored {
            armored = Some(request);
        }
        clearances.push(layout.clearance.to_engine());
        stands.push(Stand {
            name: role.label().to_string(),
            position: Vec3::ZERO,
            design: layout.design,
            look: layout.look,
            wreck: false,
        });
    }
    let armored = armored.expect("ShipRoleType::ALL carries Armored");
    let wreck = generate_wreck(snapshot, armored)
        .unwrap_or_else(|failure| panic!("faction_palettes: wreck: {failure}"));
    clearances.push(wreck.clearance.to_engine());
    stands.push(Stand {
        name: WRECK_NAME.to_string(),
        position: Vec3::ZERO,
        design: wreck.design,
        look: wreck.look,
        wreck: true,
    });

    let pitch = clearances.iter().copied().fold(0.0, f32::max) * 2.0 + STAND_GAP;
    let middle = (stands.len() as f32 - 1.0) * 0.5;
    for (index, stand) in stands.iter_mut().enumerate() {
        stand.position = Vec3::NEG_X * ((index as f32 - middle) * pitch);
    }
    let reach = stands
        .iter()
        .zip(&clearances)
        .map(|(stand, clearance)| stand.position.length() + clearance)
        .fold(1.0, f32::max);
    let clearance = clearances.iter().copied().fold(1.0, f32::max);
    Stage {
        stands,
        light_scale: clearance * 0.5,
        // Off the bows: -Z is ahead of an unturned hull.
        camera_position: Meters3::from_engine(Vec3::new(0.0, reach * 0.5, -reach * 1.3)),
        pitch,
        clearance,
    }
}

/// The highest advancement step at which the snapshot serves `role`.
fn highest_eligible_advancement(snapshot: &ShipPartSnapshot, role: ShipRoleType) -> f32 {
    (0..=ADVANCEMENT_STEPS)
        .rev()
        .map(|step| step as f32 / ADVANCEMENT_STEPS as f32)
        .find(|advancement| snapshot.eligible_roles(*advancement).contains(&role))
        .unwrap_or_else(|| {
            panic!(
                "faction_palettes: the base snapshot serves no {} at any advancement",
                role.label()
            )
        })
}

/// The request and layout of the first hull seed of the search range that
/// lays out.
fn first_hull_layout(
    snapshot: &ShipPartSnapshot,
    civilization: CivilizationId,
    role: ShipRoleType,
    advancement: f32,
) -> (ShipLayoutRequest, ShipLayout) {
    let mut last_failure = None;
    for seed in FIRST_HULL_SEED..FIRST_HULL_SEED + HULL_SEED_SEARCH {
        let request = ShipLayoutRequest {
            seed,
            civilization,
            role,
            advancement,
            size: ShipSizeType::Advancement,
            spare_drive: ShipSpareDriveType::Without,
            mining: ShipMiningType::Drawn,
        };
        match generate_ship(snapshot, request) {
            Ok(layout) => return (request, layout),
            Err(failure) => last_failure = Some(failure),
        }
    }
    panic!(
        "faction_palettes: no {} hull seed lays out: {}",
        role.label(),
        last_failure.expect("the search range is non-empty"),
    );
}

/// `look` in `palette`, keeping the role finish the generator gave it.
fn worn(look: &ShipLook, palette: &FactionPaletteDesignId) -> ShipLook {
    let mut look = look.clone();
    let worn = look
        .palette
        .as_mut()
        .expect("the generator dresses every hull in a palette");
    worn.id = palette.clone();
    look
}

/// The ship config of `stand` in `palette`.
fn stand_config(stand: &Stand, palette: &FactionPaletteDesignId) -> SpaceshipConfig {
    SpaceshipConfig {
        controller: SpaceshipController::None,
        allegiance: Some(Allegiance::Neutral),
        lootable: stand.wreck,
        design: ShipDesignSource::Inline(stand.design.clone()),
        look: worn(&stand.look, palette),
        ..default()
    }
}

/// Load the rows once the assets are in.
fn load_row(
    commands: Commands,
    stage: Res<Stage>,
    shown: Res<Shown>,
    grid: Option<Res<Grid>>,
    sections: Res<GameSections>,
    styles: Res<GameStyles>,
    game_assets: Res<GameAssets>,
) {
    let rows = rows_on_stage(&shown, grid.as_deref());
    load_scenario(commands, &stage, &rows, &sections, &styles, &game_assets);
}

/// Load one row per palette of `rows`, under the three-point rig. The wrecks
/// stand when the scenario is loaded, as derelicts.
fn load_scenario(
    mut commands: Commands,
    stage: &Stage,
    rows: &[FactionPaletteDesignId],
    sections: &GameSections,
    styles: &GameStyles,
    game_assets: &GameAssets,
) {
    let ships = rows.iter().enumerate().flat_map(|(row, palette)| {
        let rise = row_rise(stage, row, rows.len());
        stage
            .stands
            .iter()
            .filter(|stand| !stand.wreck)
            .map(move |stand| {
                let id = stand_id(stand, palette, rows.len());
                EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
                    base: BaseScenarioObjectConfig {
                        id: id.clone(),
                        name: id,
                        position: Meters3::from_engine(stand.position + rise),
                        rotation: Quat::from_rotation_y(SHIP_YAW),
                    },
                    kind: ScenarioObjectKind::Spaceship(stand_config(stand, palette)),
                })
            })
    });
    let camera = EventActionConfig::SetCamera(SetCameraActionConfig {
        position: camera_for_rows(stage, rows.len()),
        look_at: Meters3::ZERO,
        blend: None,
    });
    let actions = ships
        .chain(ThreePointRig::around("stand", Meters3::ZERO, stage.light_scale).actions())
        .chain(std::iter::once(camera))
        .collect();
    let scenario = ScenarioConfig {
        description: "Generated hulls of one civilization in one faction palette".to_string(),
        events: vec![ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnStart,
            once: None,
            filters: vec![],
            actions,
        }],
        ..ScenarioConfig::new(
            "faction_palettes".to_string(),
            "Faction Palettes".to_string(),
            game_assets.cubemap.clone().into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    };
    let errors = lint_errors(
        &scenario,
        sections,
        &GameItems::default(),
        styles,
        &KnownAsteroidDesigns::default(),
    );
    assert!(
        errors.is_empty(),
        "faction_palettes: a stand is content the game would refuse:\n  {}",
        errors.join("\n  ")
    );
    commands.trigger(LoadScenario::strict(scenario));
}

/// Stand each row's wreck as the open world spawns a derelict: with
/// [`DerelictShipMarker`] in the root's bundle. A scenario action has no
/// derelict field.
fn stand_the_wreck(
    _: On<ScenarioLoaded>,
    mut commands: Commands,
    stage: Res<Stage>,
    shown: Res<Shown>,
    grid: Option<Res<Grid>>,
) {
    let rows = rows_on_stage(&shown, grid.as_deref());
    for (row, palette) in rows.iter().enumerate() {
        let rise = row_rise(&stage, row, rows.len());
        for stand in stage.stands.iter().filter(|stand| stand.wreck) {
            let id = stand_id(stand, palette, rows.len());
            commands.spawn((
                base_scenario_object(&BaseScenarioObjectConfig {
                    id: id.clone(),
                    name: id,
                    position: Meters3::from_engine(stand.position + rise),
                    rotation: Quat::from_rotation_y(SHIP_YAW),
                }),
                spaceship_scenario_object(stand_config(stand, palette)),
                DerelictShipMarker,
            ));
        }
    }
}

/// `]` shows the next palette of the catalog, `[` the previous one.
fn change_palette_on_key(
    keys: Res<ButtonInput<KeyCode>>,
    styles: Res<GameStyles>,
    mut shown: ResMut<Shown>,
) {
    let step = if keys.just_pressed(KeyCode::BracketRight) {
        1
    } else if keys.just_pressed(KeyCode::BracketLeft) {
        styles.palettes.len() - 1
    } else {
        return;
    };
    let at = styles
        .palettes
        .iter()
        .position(|palette| palette.id == shown.0)
        .unwrap_or(0);
    shown.0 = styles.palettes[(at + step) % styles.palettes.len()]
        .id
        .clone();
}

/// Load the row again when the palette shown changes. The first run only
/// notes the palette the boot load used: change detection on a resource
/// inserted at build reads as changed on any first run.
fn reload_on_change(
    mut loaded: Local<Option<FactionPaletteDesignId>>,
    commands: Commands,
    stage: Res<Stage>,
    shown: Res<Shown>,
    sections: Res<GameSections>,
    styles: Res<GameStyles>,
    game_assets: Res<GameAssets>,
) {
    match loaded.as_ref() {
        None => *loaded = Some(shown.0.clone()),
        Some(palette) if *palette == shown.0 => {}
        Some(_) => {
            *loaded = Some(shown.0.clone());
            load_scenario(
                commands,
                &stage,
                std::slice::from_ref(&shown.0),
                &sections,
                &styles,
                &game_assets,
            );
        }
    }
}

/// The looks light: a flat grey backdrop in place of the skybox and an
/// ambient floor. Runs each frame, since the loader hangs the skybox on the
/// scenario camera some frames after the camera is up.
fn looks_rig(
    mut commands: Commands,
    mut cameras: Query<(Entity, &mut Camera, Has<Skybox>), With<ScenarioCameraMarker>>,
) {
    for (entity, mut camera, skybox) in &mut cameras {
        if skybox {
            camera.clear_color = ClearColorConfig::Custom(LOOKS_BACKDROP);
            commands
                .entity(entity)
                .remove::<Skybox>()
                .insert(AmbientLight {
                    brightness: LOOKS_AMBIENT,
                    ..default()
                });
        }
    }
}

/// Name the palette shown in the top left corner.
fn label_the_palette(
    mut commands: Commands,
    shown: Res<Shown>,
    styles: Option<Res<GameStyles>>,
    mut q_label: Query<&mut Text, With<PaletteLabel>>,
) {
    let Some(styles) = styles else { return };
    let name = styles
        .get_palette(&shown.0)
        .map_or("unknown", |palette| palette.name.as_str());
    let text = format!("{name} ({})   [ ] palette", shown.0);
    if let Some(mut label) = q_label.iter_mut().next() {
        if label.0 != text {
            label.0 = text;
        }
        return;
    }
    commands.spawn((
        Name::new("Palette Label"),
        PaletteLabel,
        Text::new(text),
        TextFont {
            font_size: FontSize::Px(20.0),
            ..default()
        },
        TextColor(Color::BLACK),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(12.0),
            left: Val::Px(12.0),
            ..default()
        },
    ));
}

mod smoke {
    use std::sync::Arc;

    use nova_protocol::nova_debug::harness::{shoot, AutopilotPlugin};

    use super::*;

    /// The palettes the walk shows when `NOVA_PALETTE_WALK` is unset: four hues
    /// apart on the wheel, the four of the v0.19.0 news grid.
    const WALK: [&str; 4] = ["base/crimson", "base/emerald", "base/ochre", "base/sky"];

    /// The palettes the walk shows: the comma list in `NOVA_PALETTE_WALK`, or
    /// [`WALK`].
    fn walk() -> Vec<&'static str> {
        match std::env::var("NOVA_PALETTE_WALK") {
            // The script holds each id for the whole run.
            Ok(list) => list
                .split(',')
                .map(str::trim)
                .filter(|id| !id.is_empty())
                .map(|id| &*Box::leak(id.to_string().into_boxed_str()))
                .collect(),
            Err(_) => WALK.to_vec(),
        }
    }
    /// Seconds a row gets to load, clad and dress on a software GPU.
    const SETUP_SECS: f32 = 300.0;
    /// Seconds a shot gets to land.
    const SHOT_SECS: f32 = 120.0;

    /// Every mesh under `root`, with its material's base colour.
    fn mesh_colours(world: &World, root: Entity) -> Vec<(Entity, Color)> {
        let materials = world.resource::<Assets<StandardMaterial>>();
        let mut out = Vec::new();
        let mut stack = vec![root];
        while let Some(entity) = stack.pop() {
            if let Some(material) = world.get::<MeshMaterial3d<StandardMaterial>>(entity) {
                if let Some(material) = materials.get(&material.0) {
                    out.push((entity, material.base_color));
                }
            }
            if let Some(children) = world.get::<Children>(entity) {
                stack.extend(children.iter());
            }
        }
        out
    }

    /// Whether `entity` has a mesh under it.
    fn has_mesh(world: &World, entity: Entity) -> bool {
        world.get::<Mesh3d>(entity).is_some()
            || world
                .get::<Children>(entity)
                .is_some_and(|children| children.iter().any(|child| has_mesh(world, child)))
    }

    /// Whether `color` is the greeble key magenta.
    fn is_key(color: Color) -> bool {
        let linear = color.to_linear();
        linear.red > 0.95 && linear.green < 0.05 && linear.blue > 0.95
    }

    /// One full row stands in each of `palettes` and nothing else stands,
    /// and every greeble model is in.
    fn dressed(palettes: Vec<String>) -> Arc<dyn Fn(&World) -> bool + Send + Sync> {
        Arc::new(move |world: &World| {
            let Some(mut roots) =
                world.try_query_filtered::<&ShipStyle, With<SpaceshipRootMarker>>()
            else {
                return false;
            };
            let worn: Vec<_> = roots.iter(world).collect();
            let stands = world.resource::<Stage>().stands.len();
            let Some(mut decor) = world.try_query_filtered::<Entity, With<ShipDecorMarker>>()
            else {
                return false;
            };
            let wearing = |palette: &str| {
                worn.iter()
                    .filter(|style| {
                        style
                            .palette
                            .as_ref()
                            .is_some_and(|worn| worn.id.as_str() == palette)
                    })
                    .count()
            };
            worn.len() == stands * palettes.len()
                && palettes.iter().all(|palette| wearing(palette) == stands)
                && decor.iter(world).all(|piece| has_mesh(world, piece))
        })
    }

    /// One full row wears `palette`; each of its hulls' plates carry the
    /// palette's top colour for its role, the civilian hull's keyed greebles
    /// took that colour, and no mesh is magenta. Logs the draw count of the
    /// row.
    fn assert_the_row(world: &mut World, palette: &str) {
        let catalog = world.resource::<GameStyles>().clone();
        let config = catalog
            .get_palette(&palette.into())
            .unwrap_or_else(|| panic!("faction_palettes: '{palette}' is not in the catalog"));
        let roots: Vec<(Entity, String, ShipStyle)> = world
            .query_filtered::<(Entity, &Name, &ShipStyle), With<SpaceshipRootMarker>>()
            .iter(world)
            .map(|(entity, name, style)| (entity, name.to_string(), style.clone()))
            .filter(|(_, _, style)| {
                style
                    .palette
                    .as_ref()
                    .is_some_and(|worn| worn.id.as_str() == palette)
            })
            .collect();
        assert_eq!(
            roots.len(),
            world.resource::<Stage>().stands.len(),
            "faction_palettes: one full row wears {palette}"
        );
        let decor: Vec<Entity> = world
            .query_filtered::<Entity, With<ShipDecorMarker>>()
            .iter(world)
            .collect();
        let mut meshes = 0;
        let mut tinted_total = 0;
        for (root, name, style) in &roots {
            let worn = style
                .palette
                .as_ref()
                .unwrap_or_else(|| panic!("faction_palettes: {name} wears no palette"));
            assert_eq!(
                worn.id.as_str(),
                palette,
                "faction_palettes: {name} palette"
            );
            let top = config.roles.get(worn.role).top.color;
            let colours = mesh_colours(world, *root);
            meshes += colours.len();
            assert!(
                colours.iter().all(|(_, colour)| !is_key(*colour)),
                "faction_palettes: {name} shows magenta in {palette}"
            );
            assert!(
                colours.iter().any(|(_, colour)| *colour == top),
                "faction_palettes: {name} plates do not wear the {palette} top colour"
            );
            let tinted = decor
                .iter()
                .filter(|piece| is_under(world, **piece, *root))
                .flat_map(|piece| mesh_colours(world, *piece))
                .filter(|(_, colour)| *colour == top)
                .count();
            if name.starts_with(ShipRoleType::Civilian.label()) {
                assert!(
                    tinted > 0,
                    "faction_palettes: no keyed greeble on {name} took the {palette} tint"
                );
            }
            tinted_total += tinted;
        }
        info!(
            "faction_palettes: PASS {palette}: {} hulls, {} greebles, {tinted_total} tinted \
             greeble meshes, {meshes} meshes drawn",
            roots.len(),
            decor.len()
        );
    }

    /// Whether `entity` is `root` or under it.
    fn is_under(world: &World, entity: Entity, root: Entity) -> bool {
        let mut at = entity;
        loop {
            if at == root {
                return true;
            }
            match world.get::<ChildOf>(at) {
                Some(parent) => at = parent.parent(),
                None => return false,
            }
        }
    }

    /// The grid's shot.
    const GRID_SHOT: &str = "faction-palette-grid.png";

    /// Stand the grid of `palettes`: the label goes, and the rows load.
    fn stand_the_grid(palettes: Vec<&'static str>) -> impl Fn(&mut World) + Send + Sync {
        move |world: &mut World| {
            let labels: Vec<Entity> = world
                .query_filtered::<Entity, With<PaletteLabel>>()
                .iter(world)
                .collect();
            for label in labels {
                world.entity_mut(label).despawn();
            }
            world.insert_resource(Grid(palettes.iter().map(|id| (*id).into()).collect()));
            world
                .run_system_cached(load_row)
                .expect("the row loader runs");
        }
    }

    /// The grid steps: every palette of the walk in one scene, every row
    /// checked, then all rows shot at once.
    fn grid_steps(
        script: AutopilotPlugin<GameStates>,
        walked: Vec<&'static str>,
    ) -> AutopilotPlugin<GameStates> {
        let palettes: Vec<String> = walked.iter().map(|id| (*id).to_string()).collect();
        let checked = palettes.clone();
        script
            .step("faction palettes: stand the grid")
            .on_enter(stand_the_grid(walked))
            .until(dressed(palettes))
            .deadline(SETUP_SECS)
            .add()
            .step("faction palettes: settle the grid")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("faction palettes: check every row")
            .on_enter(move |world: &mut World| {
                for palette in &checked {
                    assert_the_row(world, palette);
                }
            })
            .add()
            .step("faction palettes: shoot the grid")
            .on_enter(|world: &mut World| {
                hide_hud(world);
                shoot(world, GRID_SHOT);
            })
            .until(shot_written(GRID_SHOT))
            .deadline(SHOT_SECS)
            .add()
    }

    /// The smoke walk: each palette of [`walk`] checked and shot, then all of
    /// them in one grid, checked and shot.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        let mut script = AutopilotPlugin::<GameStates>::new()
            .step("faction palettes: reach the row")
            .until(scenario_is_built())
            .deadline(SETUP_SECS)
            .add();
        for palette in walk() {
            let shot = format!(
                "faction-palette-{}.png",
                palette.rsplit('/').next().unwrap_or(palette)
            );
            script = script
                .step(format!("faction palettes: show {palette}"))
                .on_enter(move |world: &mut World| {
                    world.resource_mut::<Shown>().0 = palette.into();
                })
                .until(dressed(vec![palette.to_string()]))
                .deadline(SETUP_SECS)
                .add()
                .step(format!("faction palettes: settle {palette}"))
                .until(frames(SETTLE_FRAMES))
                .add()
                .step(format!("faction palettes: check {palette}"))
                .on_enter(move |world: &mut World| assert_the_row(world, palette))
                .add()
                .step(format!("faction palettes: shoot {palette}"))
                .on_enter({
                    let shot = shot.clone();
                    move |world: &mut World| {
                        hide_hud(world);
                        shoot(world, &shot);
                    }
                })
                .until(shot_written(shot))
                .deadline(SHOT_SECS)
                .add();
        }
        grid_steps(script, walk())
    }
}
