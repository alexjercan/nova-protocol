//! ui_gallery: a clickable MOCK of the menu screens, drawn in the game's own
//! chrome so each screen reads as part of the game. It is built from
//! `nova_ui::widget` and bevy alone: every save, seed and role is hard-coded
//! data under `ui_gallery/data.rs`, and every click moves that data so the
//! owner can judge how the screens look AND react. The Tab interface pages
//! are not mocked here: the game draws them, and each has its own sandbox
//! (`job_board_sandbox`, `map_sectors_sandbox`, `inventory_sandbox`,
//! `ship_page_sandbox`, `ships_stations_sandbox`, `production_sandbox`); the
//! kit parts are in `ui_kit_gallery`.
//!
//! The top bar switches between three pages: `Load` (the menu's LOAD panel
//! with a 3D save preview and the save's fleet), `New Game` (the main menu
//! with its two-step New Game modal: name, seed and seed preview, then the
//! role list with a spinning hull) and `Icons` (the kit's image well with a
//! picture and with its icon fallback, then every icon mask at three
//! sizes). `S` flips the theme; a text field keeps the keys while it is
//! focused.
//!
//! Interactive run:  `cargo run --example ui_gallery`.
//! Capture every page: `NOVA_CAPTURE=1 NOVA_CAPTURE_DIR=target/gallery cargo
//! run --example ui_gallery --features debug` -> ui_gallery-<page>.png,
//! with one shot per New Game step.
//!
//! Headless smoke test (needs a display, e.g. `Xvfb :99 & DISPLAY=:99`):
//! ```text
//! NOVA_AUTOPILOT=1 cargo run --example ui_gallery --features debug
//! # look for: `nova harness: reached Playing`,
//! #           `gallery: <beat>` verdict lines,
//! #           `autopilot: cycle complete, no panic`
//! ```
//!
//! Like `widget_zoo`, the gallery carries `GameStates` and steps into
//! `Playing` in `Startup` purely so the shared harness can drive it.

#[path = "ui_gallery/chart3d.rs"]
mod chart3d;
#[path = "ui_gallery/chrome.rs"]
mod chrome;
#[path = "ui_gallery/data.rs"]
mod data;
#[path = "ui_gallery/icon_sheet.rs"]
mod icon_sheet;
#[path = "ui_gallery/icons.rs"]
mod icons;
#[path = "ui_gallery/load.rs"]
mod load;
#[path = "ui_gallery/new_game.rs"]
mod new_game;

use bevy::{prelude::*, ui::IsDefaultUiCamera, ui_widgets::Activate};
use chart3d::{ChartOrbits, ChartPointer, SceneAssets};
use chrome::{fade_toasts, spawn_toast, text};
use clap::Parser;
use data::{next_seed, INITIAL_SEED};
use icons::GalleryIcons;
use nova_protocol::prelude::GameStates;
use nova_ui::{
    prelude::*,
    theme::{
        base::base_ui_themes, ActiveUiTheme, UiColorType, HARDWARE_THEME_ID, PHOSPHOR_THEME_ID,
    },
    widget::ThemedFill,
    NovaUiPlugin,
};

#[derive(Parser)]
#[command(name = "ui_gallery")]
#[command(version = "2.0.0")]
#[command(
    about = "A clickable mock of the load and new game screens in the game's chrome",
    long_about = None
)]
struct Cli;

// The `Name`s the harness clicks by. Rows and buttons that exist per record
// take the record's id as a suffix (`Gallery Accept 4`), so a name resolves
// to exactly one entity on every page.
pub const PAGE_LOAD: &str = "Gallery Page Load";
pub const PAGE_NEW_GAME: &str = "Gallery Page NewGame";
pub const PAGE_ICONS: &str = "Gallery Page Icons";
pub const THEME_HARDWARE: &str = "Gallery Theme Hardware";
pub const THEME_PHOSPHOR: &str = "Gallery Theme Phosphor";
pub const TOAST: &str = "Gallery Toast";
pub const SAVE_ROW_PREFIX: &str = "Gallery Save Row";
pub const CONTINUE: &str = "Gallery Continue";
pub const LOAD_PREVIEW: &str = "Gallery Load Preview";
pub const LOAD_LOAD: &str = "Gallery Load";
pub const LOAD_DELETE: &str = "Gallery Delete";
pub const FLEET_SHIP: &str = "Gallery Fleet Ship";
pub const FLEET_OWNED_SHIPS: &str = "Gallery Fleet Owned Ships";
pub const FLEET_ESCORTS: &str = "Gallery Fleet Escorts";
pub const FLEET_OWNED_STATIONS: &str = "Gallery Fleet Owned Stations";
pub const NO_OPEN_OBJECTIVES: &str = "Gallery No Open Objectives";
pub const MENU_NEW_GAME: &str = "Gallery Menu New Game";
pub const NEW_GAME_PANEL: &str = "Gallery New Game Panel";
pub const NEW_GAME_NEXT: &str = "Gallery New Game Next";
pub const NEW_GAME_BACK: &str = "Gallery New Game Back";
pub const NEW_GAME_CANCEL: &str = "Gallery New Game Cancel";
pub const HULL_VIEWPORT: &str = "Gallery Hull Viewport";
pub const RANDOMIZE: &str = "Gallery Randomize";
pub const SEED_FIELD: &str = "Gallery Seed";
pub const WORLD_NAME_FIELD: &str = "Gallery World Name";
pub const SEED_PREVIEW: &str = "Gallery Seed Preview";
pub const ROLE_PREFIX: &str = "Gallery Role";
pub const CREATE: &str = "Gallery Create";
pub const ICON_SHEET: &str = "Gallery Icon Sheet";
pub const WELL_PICTURE: &str = "Gallery Well Picture";
pub const WELL_ICON: &str = "Gallery Well Icon";
/// The picture the Icons page's image well shows: a scenario thumbnail, a
/// game render at 16:9, which the well cuts to 2:1.
const WELL_PICTURE_PATH: &str = "base/thumbnails/season_one_chapter_one.png";

/// The picture the Icons page's image well shows.
#[derive(Resource)]
pub struct GalleryPicture(pub Handle<Image>);

fn main() -> AppExit {
    let _ = Cli::parse();
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            resolution: (1600, 900).into(),
            title: "nova_ui gallery".into(),
            ..default()
        }),
        ..default()
    }));
    app.add_plugins(NovaUiPlugin);
    app.insert_resource(GameUiThemes(base_ui_themes()));
    app.add_observer(button_on_setting::<SelectedUiTheme>);
    app.add_observer(button_on_setting::<GalleryPage>);
    app.add_observer(chart3d::on_scene_target_removed);
    app.init_resource::<GalleryPage>();
    app.init_resource::<LoadState>();
    app.init_resource::<NewGameState>();
    app.init_resource::<ChartOrbits>();
    app.init_resource::<ChartPointer>();
    #[cfg(feature = "debug")]
    app.init_resource::<Capture>();
    #[cfg(feature = "debug")]
    app.init_resource::<OrbitProbe>();
    app.init_state::<GameStates>();
    app.add_systems(
        Startup,
        (
            icons::init_gallery_icons,
            chart3d::init_tile_textures,
            setup,
            reach_playing,
        ),
    );
    app.add_systems(
        Update,
        (
            rebuild_body.run_if(body_dirty),
            toggle_theme_key,
            sync_marks::<SelectedUiTheme>.run_if(resource_changed::<SelectedUiTheme>),
            sync_marks::<GalleryPage>.run_if(resource_changed::<GalleryPage>),
            fade_toasts,
            submit_fields,
        ),
    );
    app.add_systems(
        Update,
        (
            chart3d::chart_input,
            chart3d::drive_chart_cameras,
            chart3d::spin_hulls,
        )
            .chain(),
    );
    // The targets and the labels follow the layout, after this frame's UI
    // pass has sized the nodes and placed the cameras.
    app.add_systems(
        PostUpdate,
        (
            chart3d::reconcile_scene_targets,
            chart3d::project_chart_labels,
        )
            .chain()
            .after(bevy::ui::UiSystems::Layout)
            .after(bevy::transform::TransformSystems::Propagate),
    );
    #[cfg(feature = "debug")]
    app.add_systems(Update, drive_capture);

    #[cfg(feature = "debug")]
    {
        app.add_plugins(nova_probe::NovaProbePlugin::default());
        if std::env::var_os("NOVA_AUTOPILOT").is_some() {
            app.add_systems(OnEnter(GameStates::Playing), || {
                info!("{}", nova_protocol::nova_debug::harness::REACHED_PLAYING)
            });
        }
        app.add_plugins(gallery_script());
    }

    app.run()
}

/// One unconditional step into `Playing`, so the harness can drive the app.
fn reach_playing(mut next: ResMut<NextState<GameStates>>) {
    next.set(GameStates::Playing);
}

// ---------------------------------------------------------------------------
// State
// ---------------------------------------------------------------------------

/// The page the top bar shows.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum GalleryPage {
    #[default]
    Load,
    NewGame,
    Icons,
}

impl GalleryPage {
    const ALL: [(GalleryPage, &'static str, &'static str); 3] = [
        (GalleryPage::Load, "Load", PAGE_LOAD),
        (GalleryPage::NewGame, "New Game", PAGE_NEW_GAME),
        (GalleryPage::Icons, "Icons", PAGE_ICONS),
    ];
}

/// The Load page's selected save.
#[derive(Resource, Default)]
pub struct LoadState {
    pub selected: usize,
}

/// Which step of the New Game modal is up, or none while it is closed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NewGameStep {
    Closed,
    World,
    Role,
}

/// The New Game modal's step, seed, role and world name. The values live
/// here, not in the fields, so Back and Next show what was committed.
#[derive(Resource)]
pub struct NewGameState {
    pub step: NewGameStep,
    pub seed: u64,
    pub role: usize,
    pub world_name: String,
}

impl Default for NewGameState {
    fn default() -> Self {
        Self {
            step: NewGameStep::World,
            seed: INITIAL_SEED,
            role: 0,
            world_name: "Dust Gate run".into(),
        }
    }
}

#[derive(Component)]
struct GalleryRoot;
#[derive(Component)]
struct GalleryBody;

/// What a click does. Every variant writes one resource and `rebuild_body`
/// re-renders the page.
#[derive(Component, Clone, Copy)]
pub enum Click {
    Save(usize),
    Randomize,
    Role(usize),
    NewGameStep(NewGameStep),
    /// Next commits the typed name and seed first, and refuses a bad seed.
    NewGameNext,
    Create,
}

/// The page rebuilds when any page state or the theme moves. The theme is
/// in the set because the 3D scenes bake their tints at build time.
fn body_dirty(
    page: Res<GalleryPage>,
    load: Res<LoadState>,
    new_game: Res<NewGameState>,
    theme: Res<ActiveUiTheme>,
) -> bool {
    page.is_changed() || load.is_changed() || new_game.is_changed() || theme.is_changed()
}

// ---------------------------------------------------------------------------
// Chrome
// ---------------------------------------------------------------------------

fn setup(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.spawn((Camera2d, IsDefaultUiCamera));
    commands.insert_resource(UiFont(
        asset_server.load("fonts/SGr-IosevkaTerm-Medium.ttf"),
    ));
    commands.insert_resource(GalleryPicture(asset_server.load(WELL_PICTURE_PATH)));
    commands
        .spawn((
            GalleryRoot,
            Node {
                flex_direction: FlexDirection::Column,
                padding: UiRect::axes(px(20), px(12)),
                row_gap: px(10),
                ..window_root()
            },
            BackgroundColor(Color::NONE),
            ThemedFill::new(UiColorType::Background),
        ))
        .with_children(top_bar);
}

/// The persistent header: the title, the page control and the Theme control.
fn top_bar(root: &mut ChildSpawnerCommands) {
    root.spawn(Node {
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::Center,
        column_gap: px(16),
        flex_shrink: 0.0,
        ..default()
    })
    .with_children(|bar| {
        bar.spawn(text("NOVA UI // GALLERY", 18.0, UiColorType::Text));
        bar.spawn(segmented_container()).with_children(|seg| {
            for (page, label, name) in GalleryPage::ALL {
                let mut b = seg.spawn((
                    segmented_option_fit(label),
                    ButtonValue(page),
                    Name::new(name),
                ));
                if page == GalleryPage::default() {
                    b.insert(Selected);
                }
            }
        });
        bar.spawn(Node {
            flex_grow: 1.0,
            ..default()
        });
        bar.spawn(text("Theme", 12.0, UiColorType::TextMuted));
        bar.spawn(segmented_container()).with_children(|seg| {
            for (label, id, name) in [
                ("Phosphor", PHOSPHOR_THEME_ID, THEME_PHOSPHOR),
                ("Hardware", HARDWARE_THEME_ID, THEME_HARDWARE),
            ] {
                let mut b = seg.spawn((
                    segmented_option(label),
                    ButtonValue(SelectedUiTheme(id.to_string())),
                    Name::new(name),
                ));
                if id == PHOSPHOR_THEME_ID {
                    b.insert(Selected);
                }
            }
        });
    });
}

/// Despawn the body and respawn the current page from its state.
#[expect(
    clippy::too_many_arguments,
    reason = "one Res per gallery state; each page reads its own"
)]
fn rebuild_body(
    mut commands: Commands,
    page: Res<GalleryPage>,
    load: Res<LoadState>,
    new_game: Res<NewGameState>,
    icons: Res<GalleryIcons>,
    picture: Res<GalleryPicture>,
    mut assets: SceneAssets,
    roots: Query<Entity, With<GalleryRoot>>,
    bodies: Query<Entity, With<GalleryBody>>,
) {
    for body in &bodies {
        commands.entity(body).despawn();
    }
    let Ok(root) = roots.single() else {
        return;
    };
    commands.entity(root).with_children(|root| {
        root.spawn((
            GalleryBody,
            Node {
                flex_grow: 1.0,
                min_height: px(0),
                flex_direction: FlexDirection::Column,
                row_gap: px(12),
                ..default()
            },
        ))
        .with_children(|body| match *page {
            GalleryPage::Load => load::load_page(body, &icons, &mut assets, &load),
            GalleryPage::NewGame => new_game::new_game_page(body, &icons, &mut assets, &new_game),
            GalleryPage::Icons => icon_sheet::icon_sheet_page(body, &icons, &picture.0),
        });
    });
}

/// Move the `Selected` mark of a `ButtonValue<T>` group onto the live value,
/// for the groups that are written from outside their own buttons (the `S`
/// key, the capture pass).
fn sync_marks<T: Resource + PartialEq + Clone>(
    mut commands: Commands,
    value: Res<T>,
    buttons: Query<(Entity, &ButtonValue<T>, Has<Selected>)>,
) {
    for (entity, button, marked) in &buttons {
        let wanted = button.0 == *value;
        if wanted == marked {
            continue;
        }
        let mut entity = commands.entity(entity);
        if wanted {
            entity.try_insert(Selected);
        } else {
            entity.try_remove::<Selected>();
        }
    }
}

/// `S` flips the theme, unless a text field has the keys.
fn toggle_theme_key(
    keys: Res<ButtonInput<KeyCode>>,
    typing: Query<(), With<TextFieldFocused>>,
    mut selected: ResMut<SelectedUiTheme>,
) {
    if keys.just_pressed(KeyCode::KeyS) && typing.is_empty() {
        let next = if selected.0 == PHOSPHOR_THEME_ID {
            HARDWARE_THEME_ID
        } else {
            PHOSPHOR_THEME_ID
        };
        *selected = SelectedUiTheme(next.to_string());
    }
}

/// A committed seed or world name moves the New Game state; the page then
/// rebuilds with the preview of the new seed. A seed that is not a number
/// is refused in the field.
fn submit_fields(
    mut submitted: MessageReader<TextFieldSubmitted>,
    mut commands: Commands,
    seeds: Query<(), With<new_game::SeedField>>,
    names: Query<(), With<new_game::WorldNameField>>,
    mut new_game: ResMut<NewGameState>,
) {
    for submit in submitted.read() {
        if seeds.contains(submit.entity) {
            match submit.value.trim().parse::<u64>() {
                Ok(seed) if seed != new_game.seed => new_game.seed = seed,
                Ok(_) => {}
                Err(_) => {
                    commands
                        .entity(submit.entity)
                        .insert(TextFieldError("digits only".into()));
                }
            }
        } else if names.contains(submit.entity) && new_game.world_name != submit.value {
            new_game.world_name = submit.value.clone();
        }
    }
}

// ---------------------------------------------------------------------------
// Click handling
// ---------------------------------------------------------------------------

/// Apply a click to the gallery state.
#[expect(
    clippy::too_many_arguments,
    reason = "one ResMut per gallery state; a click may land on any page"
)]
pub fn on_click(
    activate: On<Activate>,
    mut commands: Commands,
    q: Query<&Click>,
    mut load: ResMut<LoadState>,
    mut new_game: ResMut<NewGameState>,
    seeds: Query<(Entity, &TextFieldValue), With<new_game::SeedField>>,
    names: Query<&TextFieldValue, With<new_game::WorldNameField>>,
) {
    let Ok(click) = q.get(activate.entity) else {
        return;
    };
    match *click {
        Click::Save(i) => {
            load.selected = i;
        }
        Click::Randomize => {
            new_game.seed = next_seed(new_game.seed);
        }
        Click::Role(i) => {
            new_game.role = i;
        }
        Click::NewGameStep(step) => {
            new_game.step = step;
        }
        Click::NewGameNext => {
            let seed = seeds.iter().next();
            let name = names.iter().next();
            match seed.map(|(entity, value)| (entity, value.0.trim().parse::<u64>())) {
                Some((_, Ok(seed))) => {
                    new_game.seed = seed;
                }
                Some((entity, Err(_))) => {
                    commands
                        .entity(entity)
                        .insert(TextFieldError("digits only".into()));
                    return;
                }
                None => {}
            }
            if let Some(name) = name {
                new_game.world_name = name.0.clone();
            }
            new_game.step = NewGameStep::Role;
        }
        Click::Create => {
            spawn_toast(
                &mut commands,
                &format!("Created {}", new_game.world_name),
                &format!(
                    "seed {}, {} start",
                    new_game.seed,
                    data::ROLES[new_game.role].name
                ),
            );
            new_game.step = NewGameStep::Closed;
        }
    }
}

// ---------------------------------------------------------------------------
// Capture
// ---------------------------------------------------------------------------

#[cfg(feature = "debug")]
#[derive(Resource, Default)]
struct Capture {
    /// Under the autopilot the pass waits for the script's last beat to arm
    /// it, so the two do not fight over the page.
    armed: bool,
    stage: usize,
    wait: u32,
    pending: Option<String>,
    finished: bool,
}

/// The shots: a page, the New Game step to show on it, the theme to take it
/// in, and the file.
#[cfg(feature = "debug")]
const SHOTS: [(GalleryPage, NewGameStep, &str, &str); 6] = [
    (
        GalleryPage::Load,
        NewGameStep::World,
        PHOSPHOR_THEME_ID,
        "ui_gallery-load.png",
    ),
    (
        GalleryPage::NewGame,
        NewGameStep::World,
        PHOSPHOR_THEME_ID,
        "ui_gallery-new-game-world.png",
    ),
    (
        GalleryPage::NewGame,
        NewGameStep::Role,
        PHOSPHOR_THEME_ID,
        "ui_gallery-new-game-role.png",
    ),
    (
        GalleryPage::Icons,
        NewGameStep::World,
        PHOSPHOR_THEME_ID,
        "ui_gallery-icons.png",
    ),
    (
        GalleryPage::Load,
        NewGameStep::World,
        HARDWARE_THEME_ID,
        "ui_gallery-load-hardware.png",
    ),
    (
        GalleryPage::Icons,
        NewGameStep::World,
        HARDWARE_THEME_ID,
        "ui_gallery-icons-hardware.png",
    ),
];

/// Frames a page gets to lay out, size its render targets and project its
/// labels before its shot.
#[cfg(feature = "debug")]
const SHOT_SETTLE_FRAMES: u32 = 60;

#[cfg(feature = "debug")]
fn drive_capture(
    mut commands: Commands,
    mut cap: ResMut<Capture>,
    mut page: ResMut<GalleryPage>,
    mut selected: ResMut<SelectedUiTheme>,
    mut new_game: ResMut<NewGameState>,
    mut exit: MessageWriter<AppExit>,
    log: Option<Res<nova_protocol::prelude::CaptureLog>>,
) {
    if !nova_protocol::prelude::capturing() || cap.finished {
        return;
    }
    let driven = std::env::var_os("NOVA_AUTOPILOT").is_some();
    if driven && !cap.armed {
        return;
    }
    if cap.wait > 0 {
        cap.wait -= 1;
        return;
    }
    if let Some(shot) = cap.pending.clone() {
        if !log.is_some_and(|log| log.wrote(&shot)) {
            return;
        }
        cap.pending = None;
    }
    let stage = cap.stage;
    if stage >= SHOTS.len() * 2 {
        cap.finished = true;
        if !driven {
            exit.write(AppExit::Success);
        }
        return;
    }
    let (wanted_page, step, theme, file) = SHOTS[stage / 2];
    if stage.is_multiple_of(2) {
        *page = wanted_page;
        *selected = SelectedUiTheme(theme.to_string());
        if new_game.step != step {
            new_game.step = step;
        }
        chrome::clear_toasts(&mut commands);
        cap.wait = SHOT_SETTLE_FRAMES;
    } else {
        shoot(file, &mut commands);
        cap.pending = Some(file.to_string());
    }
    cap.stage += 1;
}

#[cfg(feature = "debug")]
fn shoot(name: &str, commands: &mut Commands) {
    let name = name.to_string();
    commands.queue(move |world: &mut World| {
        nova_protocol::prelude::capture_window(world, &name);
        info!("ui_gallery capture: {name}");
    });
}

// ---------------------------------------------------------------------------
// Harness
// ---------------------------------------------------------------------------

/// The Load preview camera and where it stood before the orbit beat dragged
/// it.
#[cfg(feature = "debug")]
#[derive(Resource, Default)]
struct OrbitProbe {
    camera: Option<Entity>,
    before: Option<Vec3>,
}

/// The Load preview's camera, if the Load page is up.
#[cfg(feature = "debug")]
fn preview_camera(world: &mut World) -> Option<Entity> {
    let mut scenes = world.query::<(&chart3d::ChartScene, &chart3d::SceneTarget)>();
    scenes
        .iter(world)
        .find(|(scene, _)| scene.kind == chart3d::SceneKind::LoadPreview)
        .map(|(_, target)| target.camera())
}

/// The driven run: one real click per beat, by `Name`, and a verdict beat
/// after each that reads the state the click moved.
#[cfg(feature = "debug")]
fn gallery_script() -> nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates> {
    use nova_protocol::prelude::{
        resource_where, ui_node_diagnosis, ui_node_present, BEAT_DEADLINE_SECS,
    };

    let save_row = format!("{SAVE_ROW_PREFIX} 2");
    let escorted_save_row = format!("{SAVE_ROW_PREFIX} 0");
    let role = format!("{ROLE_PREFIX} 3");

    nova_protocol::nova_debug::harness::AutopilotPlugin::<GameStates>::new()
        .step("gallery: the Load page is up")
        .until(ui_node_present(CONTINUE))
        .diagnose(ui_node_diagnosis(CONTINUE))
        .deadline(BEAT_DEADLINE_SECS)
        .add()
        // Load: a row selects and fills the details card.
        .click_named(
            "gallery: select a save",
            &save_row,
            resource_where::<LoadState>(|l| l.selected == 2),
            BEAT_DEADLINE_SECS,
        )
        .step("gallery: the save is selected")
        .on_enter(|world: &mut World| {
            assert_eq!(
                count_named(world, LOAD_PREVIEW),
                1,
                "the details show the save's chart preview"
            );
            let save = &data::SAVES[world.resource::<LoadState>().selected];
            assert_eq!(save.escorts, 0, "the smoke picks a save with no escorts");
            assert_eq!(
                count_named(world, FLEET_ESCORTS),
                0,
                "a save with no escorts has no Escorts line"
            );
            assert_eq!(
                count_named(world, FLEET_OWNED_SHIPS),
                1,
                "a save with owned ships lists them"
            );
            assert_eq!(
                count_named(world, NO_OPEN_OBJECTIVES),
                1,
                "a save with nothing open says so"
            );
            info!(
                "gallery: save selected {}, no Escorts line, {} owned ships",
                save.world, save.owned_ships
            );
        })
        .add()
        .click_named(
            "gallery: select the escorted save",
            &escorted_save_row,
            resource_where::<LoadState>(|l| l.selected == 0),
            BEAT_DEADLINE_SECS,
        )
        .step("gallery: the escorted save lists its escorts")
        .on_enter(|world: &mut World| {
            assert_eq!(
                count_named(world, FLEET_ESCORTS),
                1,
                "a save with escorts has the Escorts line"
            );
            info!("gallery: escorted save shows the Escorts line");
        })
        .add()
        // Orbit: a drag on the Load preview's orbit moves its camera.
        .step("gallery: orbit the Load preview")
        .on_enter(|world: &mut World| {
            let camera = preview_camera(world).expect("the Load preview has a camera");
            let before = world.get::<Transform>(camera).map(|t| t.translation);
            *world.resource_mut::<OrbitProbe>() = OrbitProbe {
                camera: Some(camera),
                before,
            };
            world.resource_mut::<ChartOrbits>().drag(
                chart3d::SceneKind::LoadPreview,
                2,
                Vec2::new(180.0, 40.0),
            );
        })
        .until(std::sync::Arc::new(|world: &World| {
            let probe = world.resource::<OrbitProbe>();
            probe
                .camera
                .and_then(|camera| world.get::<Transform>(camera))
                .is_some_and(|t| Some(t.translation) != probe.before)
        }))
        .deadline(BEAT_DEADLINE_SECS)
        .add()
        .step("gallery: the camera moved")
        .on_enter(|world: &mut World| {
            let probe = world.resource::<OrbitProbe>();
            let before = probe.before;
            let after = probe
                .camera
                .and_then(|camera| world.get::<Transform>(camera))
                .map(|t| t.translation);
            assert_ne!(before, after, "the orbit drag must move the preview camera");
            info!("gallery: preview camera moved from {before:?} to {after:?}");
        })
        .add()
        // New Game: Randomize moves the seed and the preview, Next shows the
        // role step, a role row re-aims the hull viewport, Back returns to
        // the world step with the seed kept.
        .click_named(
            "gallery: open New Game",
            PAGE_NEW_GAME,
            ui_node_present(NEW_GAME_NEXT),
            BEAT_DEADLINE_SECS,
        )
        .click_named(
            "gallery: Randomize",
            RANDOMIZE,
            resource_where::<NewGameState>(|n| n.seed != INITIAL_SEED),
            BEAT_DEADLINE_SECS,
        )
        .click_named(
            "gallery: Next",
            NEW_GAME_NEXT,
            resource_where::<NewGameState>(|n| n.step == NewGameStep::Role),
            BEAT_DEADLINE_SECS,
        )
        .step("gallery: the role step is up")
        .until(ui_node_present(NEW_GAME_BACK))
        .diagnose(ui_node_diagnosis(NEW_GAME_BACK))
        .deadline(BEAT_DEADLINE_SECS)
        .add()
        .step("gallery: the role step replaced the world step")
        .on_enter(|world: &mut World| {
            assert_eq!(count_named(world, SEED_FIELD), 0, "the seed field is gone");
            assert_eq!(count_named(world, CREATE), 1, "Create is up");
            assert_eq!(
                hull_viewport_role(world),
                Some(0),
                "the hull viewport shows the first role"
            );
            info!("gallery: role step up, hull viewport on role 0");
        })
        .add()
        .click_named(
            "gallery: pick a role",
            &role,
            resource_where::<NewGameState>(|n| n.role == 3),
            BEAT_DEADLINE_SECS,
        )
        .step("gallery: the hull viewport follows the role")
        .until(std::sync::Arc::new(|world: &World| {
            let mut scenes = world.try_query::<&chart3d::HullScene>();
            scenes
                .as_mut()
                .is_some_and(|q| q.iter(world).any(|scene| scene.role == 3))
        }))
        .deadline(BEAT_DEADLINE_SECS)
        .add()
        .step("gallery: the hull viewport re-aimed")
        .on_enter(|world: &mut World| {
            assert_eq!(
                hull_viewport_role(world),
                Some(3),
                "the hull viewport shows the picked role"
            );
            info!(
                "gallery: hull viewport on role 3 ({})",
                data::ROLES[3].hull.display()
            );
        })
        .add()
        .click_named(
            "gallery: Back",
            NEW_GAME_BACK,
            resource_where::<NewGameState>(|n| n.step == NewGameStep::World),
            BEAT_DEADLINE_SECS,
        )
        .step("gallery: the world step is back")
        .until(ui_node_present(SEED_FIELD))
        .diagnose(ui_node_diagnosis(SEED_FIELD))
        .deadline(BEAT_DEADLINE_SECS)
        .add()
        .step("gallery: Back kept the world step's state")
        .on_enter(|world: &mut World| {
            assert_eq!(count_named(world, NEW_GAME_BACK), 0, "Back is gone");
            assert_eq!(count_named_prefix(world, ROLE_PREFIX), 0, "no role row");
            let (seed, role) = {
                let n = world.resource::<NewGameState>();
                (n.seed, n.role)
            };
            assert_ne!(seed, INITIAL_SEED, "the randomized seed is kept");
            assert_eq!(role, 3, "the picked role is kept");
            let mut fields = world.query::<(&Name, &TextFieldValue)>();
            let seed_text = fields
                .iter(world)
                .find(|(name, _)| name.as_str() == SEED_FIELD)
                .map(|(_, value)| value.0.clone());
            assert_eq!(
                seed_text,
                Some(seed.to_string()),
                "the seed field shows the kept seed"
            );
            info!("gallery: world step back with seed {seed}");
        })
        .add()
        .click_named(
            "gallery: Next again",
            NEW_GAME_NEXT,
            resource_where::<NewGameState>(|n| n.step == NewGameStep::Role),
            BEAT_DEADLINE_SECS,
        )
        .step("gallery: new game state moved")
        .on_enter(|world: &mut World| {
            let n = world.resource::<NewGameState>();
            assert_ne!(n.seed, INITIAL_SEED, "Randomize must change the seed");
            assert_eq!(n.role, 3, "the clicked role card is selected");
            let before = load::seeded_view(INITIAL_SEED, 1, 9, 2, "START").signature();
            let after = load::seeded_view(n.seed, 1, 9, 2, "START").signature();
            assert_ne!(before, after, "the seed preview must change with the seed");
            info!(
                "gallery: seed {} role {} preview {before:#x} -> {after:#x}",
                n.seed,
                data::ROLES[n.role].name
            );
        })
        .add()
        // Icons: the sheet is up, the image well with a picture and with
        // its icon.
        .click_named(
            "gallery: open Icons",
            PAGE_ICONS,
            ui_node_present(ICON_SHEET),
            BEAT_DEADLINE_SECS,
        )
        .step("gallery: the image wells show a picture and an icon")
        .on_enter(|world: &mut World| {
            for (well, picture) in [(WELL_PICTURE, true), (WELL_ICON, false)] {
                let mut named = world.query::<(&Name, &Children)>();
                let children: Vec<Entity> = named
                    .iter(world)
                    .find(|(name, _)| name.as_str() == well)
                    .map(|(_, children)| children.iter().collect())
                    .unwrap_or_else(|| panic!("the {well} stands"));
                assert_eq!(children.len(), 1, "{well} holds one child");
                let child = world.entity(children[0]);
                assert_eq!(
                    (
                        child.contains::<ImageWellPicture>(),
                        child.contains::<ImageWellIcon>()
                    ),
                    (picture, !picture),
                    "{well} shows its {}",
                    if picture { "picture" } else { "icon" }
                );
            }
            info!("gallery: the image well shows a picture, and the icon with no picture");
        })
        .add()
        // Last: when capturing, arm the capture pass and wait it out.
        .step("gallery: capture pass")
        .on_enter(|world: &mut World| {
            world.resource_mut::<Capture>().armed = true;
        })
        .until(resource_where::<Capture>(|cap| {
            cap.finished || !nova_protocol::prelude::capturing()
        }))
        .deadline(240.0)
        .add()
}

/// The role the one hull viewport shows, if a hull viewport is up.
#[cfg(feature = "debug")]
fn hull_viewport_role(world: &mut World) -> Option<usize> {
    let mut q = world.query::<&chart3d::HullScene>();
    q.iter(world).next().map(|scene| scene.role)
}

/// How many entities carry exactly the `Name` `name`.
#[cfg(feature = "debug")]
fn count_named(world: &mut World, name: &str) -> usize {
    let mut q = world.query::<&Name>();
    q.iter(world).filter(|n| n.as_str() == name).count()
}

/// How many laid-out entities carry a `Name` starting with `prefix`.
#[cfg(feature = "debug")]
fn count_named_prefix(world: &mut World, prefix: &str) -> usize {
    let mut q = world.query::<&Name>();
    q.iter(world)
        .filter(|n| n.as_str().starts_with(prefix))
        .count()
}
