//! The loading screens: the boot panel shown while the game's assets load, and
//! the scenario panel shown over a gameplay scenario swap. A content reload is
//! a RESTART, so it comes up behind the boot panel like any other launch.
//!
//! Both use the active UI theme and share one animation, driven by
//! [`Time<Real>`] rather than the virtual clock: a scenario swap can be
//! requested from a PAUSED outcome frame, where the virtual clock is stopped and
//! a virtual-clock animation would sit frozen on the exact screen that exists to
//! prove the game is still alive. Real time also makes a long frame VISIBLE - the
//! sweep jumps the distance the stall cost instead of gliding through it.
//!
//! The module also owns the load's OTHER ending: [`GameAssetsStates::Failed`],
//! where a MANDATORY asset did not resolve and there is nothing to advance to.
//! The indeterminate animation is the wrong thing to leave up there - it says
//! "working" forever - so it is replaced by a report that says what happened
//! and offers the one action the platform has.
//!
//! Change this module when the load presentation changes. The scenario
//! screen's dismissal rule is the interesting part: it is up for exactly as
//! long as the scenario is SETTLING (the engine's own spawn gate,
//! `EventWorld::is_settling`, which holds every handler while queued objects
//! land, plus `ScenarioPreload`, which holds while the scenario's glTF is still
//! arriving), with [`SCENARIO_MIN_DWELL`] as a floor and
//! [`SCENARIO_SETTLED_DELTA`] as the "the machine is smooth again" test.

use bevy::{ecs::relationship::RelatedSpawner, prelude::*};
use nova_assets::prelude::{FatalAssetFailure, GameAssetsStates};
use nova_events::prelude::EventWorld;
use nova_gameplay::prelude::GameStates;
use nova_scenario::prelude::{LoadScenario, NovaEventWorld, ScenarioPreload, ScenarioStartFailure};
use nova_training::prelude::{
    boot_field_notes, catalog_field_notes, notes_for_scenario, FieldNote, FieldNoteRotation,
    TrainingCatalog,
};
use nova_ui::{
    font::UiFont,
    prelude::{
        window_root, ActiveUiTheme, ThemedBorder, ThemedFill, ThemedText, UiColorType, FATAL_Z,
        LOADING_Z,
    },
};
#[cfg(not(target_arch = "wasm32"))]
use nova_world_base::prelude::{WorldResumeCoverMarker, WorldResumeProgress};

/// How far above the bottom edge the field-note slot sits, pixels. FAR from the
/// centred column on purpose: the note is something to read while waiting, not
/// part of the progress report, and a slot that shared the column would move the
/// sweep track whenever a note was one line shorter.
const NOTE_BOTTOM_PX: f32 = 56.0;

/// The block-cursor glyph (full block, present in the shipped Iosevka face).
const CURSOR_GLYPH: &str = "\u{2588}";
/// Cursor blink half-period, seconds (the PoC `.caret` ~1.06s blink).
const CURSOR_BLINK_SECS: f32 = 0.53;
/// Marching-dots step, seconds: the dot count cycles 0..=3 at this cadence.
const DOTS_MARCH_SECS: f32 = 0.4;

/// Sweep track width and height, pixels.
const SWEEP_TRACK: Vec2 = Vec2::new(260.0, 6.0);
/// Sweep block width, pixels.
const SWEEP_BLOCK_W: f32 = 44.0;
/// Seconds the sweep block takes to cross the track and come back.
///
/// Short on purpose. It was sized when a load cost a handful of ~300 ms frames
/// and the block had to move a VISIBLE fraction of the track between two of
/// them; the spawn now chunks across smooth frames, where the same cycle simply
/// reads as motion. Kept short so a long frame still shows as a jump.
const SWEEP_CYCLE_SECS: f32 = 1.1;

/// How long the scenario screen stays up at minimum, seconds.
///
/// The FLOOR, not the rule: the spawn gate is what normally holds the panel,
/// until every object the scenario asked for has landed. This is what stops a
/// scenario that spawns nothing from flashing a panel up and down inside two
/// RENDERED frames, which reads as a flicker rather than as a screen.
const SCENARIO_MIN_DWELL: f32 = 0.6;
/// The frame delta the scenario screen calls "settled", seconds. Past the
/// minimum dwell and the spawn gate, the panel comes down on the first frame at
/// or under this - so a machine still hitching on the newly built scene keeps
/// its cover.
const SCENARIO_SETTLED_DELTA: f32 = 0.05;
/// Hard cap on the scenario screen, seconds: a machine that never gets back
/// under [`SCENARIO_SETTLED_DELTA`] must still be given its game back. It does
/// NOT cap the spawn gate - a big scene taking longer than this to build is
/// working, not stuck, and the panel belongs over it.
const SCENARIO_MAX_DWELL: f32 = 6.0;

/// The full-screen BOOT loading panel root (despawned recursively at `Loaded`).
#[derive(Component)]
struct LoadingScreenMarker;

/// The unrecoverable-failure report root, spawned at `OnEnter(Failed)`.
///
/// Nothing despawns it: `Failed` is terminal, and the only ways out are the
/// button on it and the window's own close.
#[derive(Component)]
pub struct AssetFailureScreenMarker;

/// The dedicated 2D UI camera the boot loading screen renders through.
#[derive(Component)]
struct LoadingScreenCameraMarker;

/// The full-screen SCENARIO loading panel root, and the hold that decides when
/// it comes down.
#[derive(Component)]
struct ScenarioLoadScreenMarker {
    /// `Time<Real>` elapsed when the load was requested.
    started: f32,
}

/// The blinking block cursor text.
#[derive(Component)]
struct LoadingCursorMarker;

/// The marching-dots text after the LOADING label.
#[derive(Component)]
struct LoadingDotsMarker;

/// The block that sweeps back and forth along its track.
#[derive(Component)]
struct LoadingSweepMarker;

/// The world-resume progress line ("RESTORING SECTORS `<live>` / `<desired>`"),
/// shown while [`WorldResumeProgress`] exists and cleared to empty text
/// otherwise. Always present, on both screens, so no spawn path needs to know
/// whether a resume is in progress.
#[derive(Component)]
struct LoadingResumeLineMarker;

/// Spawns/animates/tears down the [loading screens](self).
pub struct LoadingScreenPlugin;

impl Plugin for LoadingScreenPlugin {
    fn build(&self, app: &mut App) {
        // The session's field-note rotation, shared with the menu's own card:
        // one memory of what has just been read, so a note does not come up on
        // the loading screen and then again on the menu behind it.
        app.init_resource::<FieldNoteRotation>();
        app.init_resource::<ActiveUiTheme>();
        app.add_systems(OnEnter(GameAssetsStates::Loading), spawn_loading_screen);
        app.add_systems(OnEnter(GameAssetsStates::Loaded), despawn_loading_screen);
        app.add_systems(
            OnEnter(GameAssetsStates::Failed),
            spawn_asset_failure_screen,
        );
        app.add_observer(spawn_scenario_load_screen);
        // Deliberately ungated: one animation drives EVERY screen, and they live in
        // different states, and the gate that matters is simply whether a panel
        // exists - which is what the (empty) queries already answer. Chained so a
        // panel is never taken down on a frame it was not first animated for.
        app.add_systems(
            Update,
            (animate_loading_screen, dismiss_scenario_load_screen).chain(),
        );
    }
}

/// Build a loading label that follows its theme color while it is on screen.
fn loading_text(
    text: &str,
    size: f32,
    color: UiColorType,
    font: &Handle<Font>,
    theme: &ActiveUiTheme,
) -> impl Bundle {
    (
        Text::new(text),
        TextColor(theme.color(color)),
        ThemedText::new(color),
        TextFont {
            font: FontSource::Handle(font.clone()),
            font_size: FontSize::Px(size),
            ..default()
        },
    )
}

/// Give the panel its paint immediately when a load request arrives after
/// the frame's UI theme sync. The marker keeps it live on later frames.
fn loading_fill(theme: &ActiveUiTheme, color: UiColorType) -> (BackgroundColor, ThemedFill) {
    (BackgroundColor(theme.color(color)), ThemedFill::new(color))
}

/// The shared loading panel: a full-screen backdrop over a centred
/// column - the `mark`, the LOADING line (label + marching dots + cursor), and
/// the sweep track.
///
/// One builder rather than three, so the screens cannot drift apart; the only
/// difference between them is the mark, the field note, and who despawns them.
///
/// The note is ABSOLUTELY placed against the bottom edge, so a note of one line
/// and a note of two leave the mark, the LOADING line and the sweep track in
/// exactly the same place - and a build with no notes at all draws the same
/// screen it drew before there were any.
fn loading_panel(
    mark: &str,
    font: Handle<Font>,
    note: Option<&FieldNote>,
    theme: &ActiveUiTheme,
) -> impl Bundle {
    (
        Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            row_gap: Val::Px(18.0),
            ..window_root()
        },
        loading_fill(theme, UiColorType::Background),
        children![
            loading_text(mark, 44.0, UiColorType::Text, &font, theme),
            (
                Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    ..default()
                },
                children![
                    loading_text("LOADING", 20.0, UiColorType::TextBody, &font, theme),
                    (
                        loading_text("", 20.0, UiColorType::Accent, &font, theme),
                        LoadingDotsMarker,
                    ),
                    (
                        loading_text(CURSOR_GLYPH, 20.0, UiColorType::Text, &font, theme),
                        LoadingCursorMarker,
                    ),
                ],
            ),
            (
                Node {
                    width: Val::Px(SWEEP_TRACK.x),
                    height: Val::Px(SWEEP_TRACK.y),
                    ..default()
                },
                loading_fill(theme, UiColorType::SurfaceLit),
                children![(
                    LoadingSweepMarker,
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(0.0),
                        width: Val::Px(SWEEP_BLOCK_W),
                        height: Val::Px(SWEEP_TRACK.y),
                        ..default()
                    },
                    loading_fill(theme, UiColorType::Accent),
                )],
            ),
            (
                loading_text("", 14.0, UiColorType::TextBody, &font, theme),
                LoadingResumeLineMarker,
            ),
            field_note_slot(note, &font, theme),
        ],
    )
}

/// The field-note slot: a header and the note's lines, or an empty node when
/// there is no note.
///
/// NOT interactive, and nothing here holds the load: the panel comes down on
/// the spawn gate and the settle test exactly as it did before, whether or not
/// the note has been read. A fact that extended a load to be readable would be
/// a fact that cost the player time.
fn field_note_slot(
    note: Option<&FieldNote>,
    font: &Handle<Font>,
    theme: &ActiveUiTheme,
) -> impl Bundle {
    let header = loading_text("FIELD NOTE", 12.0, UiColorType::TextMuted, font, theme);
    let lines: Vec<_> = note
        .into_iter()
        .flat_map(|note| &note.lines)
        .map(|line| {
            (
                loading_text(line, 14.0, UiColorType::TextBody, font, theme),
                TextLayout::justify(Justify::Center),
            )
        })
        .collect();
    (
        Name::new("Loading Field Note"),
        Node {
            position_type: PositionType::Absolute,
            bottom: Val::Px(NOTE_BOTTOM_PX),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: Val::Px(4.0),
            max_width: Val::Percent(80.0),
            ..default()
        },
        Pickable::IGNORE,
        Children::spawn(SpawnWith(move |slot: &mut RelatedSpawner<ChildOf>| {
            if !lines.is_empty() {
                slot.spawn(header);
                for line in lines {
                    slot.spawn(line);
                }
            }
        })),
    )
}

/// The UI font, or the engine default when the boot collection never ran (a
/// headless rig): a missing handle must not fail the screen.
fn ui_font_handle(font: Option<Res<UiFont>>) -> Handle<Font> {
    font.map(|font| font.handle()).unwrap_or_default()
}

/// Spawn the boot loading screen (camera + full-screen panel) at
/// `OnEnter(Loading)`.
///
/// It owns a 2D UI camera because nothing else renders during boot - the
/// scene/menu cameras spawn later. The UI font is preloaded in `Boot` and
/// published as [`UiFont`] at `OnExit(Boot)`, which runs before this, so the
/// handle is normally present.
fn spawn_loading_screen(
    mut commands: Commands,
    ui_font: Option<Res<UiFont>>,
    theme: Res<ActiveUiTheme>,
    time: Res<Time<Real>>,
    mut rotation: ResMut<FieldNoteRotation>,
) {
    commands.spawn((
        Name::new("LoadingScreenCamera"),
        LoadingScreenCameraMarker,
        Camera2d,
    ));

    // COMPILED notes, not loaded ones: this screen is up because the asset
    // collection is not here yet, so a note that came from content would have
    // nothing to show on the one screen that needs it most.
    let notes = boot_field_notes();
    let note = rotation.pick(&notes, note_roll(&time));
    commands.spawn((
        Name::new("LoadingScreen"),
        LoadingScreenMarker,
        loading_panel("NOVA OS", ui_font_handle(ui_font), note, &theme),
    ));
}

/// The roll a fact pick is made with.
///
/// `Time<Real>` rather than the shared RNG: the boot panel is raised before the
/// gameplay plugins' entropy source is a thing this crate can reach, and which
/// of five notes a player reads is not a decision that needs a seeded
/// generator. [`FieldNoteRotation`] is what actually guarantees the rule - no
/// immediate repeats - whatever this number is.
fn note_roll(time: &Time<Real>) -> usize {
    time.elapsed().subsec_nanos() as usize
}

/// Raise the scenario loading screen when a gameplay scenario is (re)loaded.
///
/// PLAYING ONLY. The menu loads a backdrop scenario of its own on every entry,
/// and covering the front door with a LOADING panel would both hide the menu the
/// player just asked for and swallow the frames a click needs to land.
///
/// No camera of its own: a scenario load happens inside gameplay, which always
/// has one. Re-triggering while the panel is already up (a chapter chain that
/// switches twice) restarts the hold rather than stacking a second panel.
fn spawn_scenario_load_screen(
    load: On<LoadScenario>,
    mut commands: Commands,
    state: Option<Res<State<GameStates>>>,
    time: Res<Time<Real>>,
    ui_font: Option<Res<UiFont>>,
    theme: Res<ActiveUiTheme>,
    mut rotation: ResMut<FieldNoteRotation>,
    catalog: Option<Res<TrainingCatalog>>,
    mut q_existing: Query<&mut ScenarioLoadScreenMarker>,
) {
    if !state.is_some_and(|state| *state.get() == GameStates::Playing) {
        return;
    }
    let started = time.elapsed_secs();
    if let Some(mut existing) = q_existing.iter_mut().next() {
        existing.started = started;
        return;
    }

    // The AUTHORED notes, unlike the boot screen's: this panel draws after the
    // merge, so every installed mod's lessons are here and a claim is read off
    // the lesson that owns it. The compiled set is the fallback for a catalog
    // that carries no note at all, not the normal path.
    let (authored, destination) = catalog.map_or_else(
        || (Vec::new(), Vec::new()),
        |catalog| {
            (
                catalog_field_notes(&catalog),
                notes_for_scenario(&catalog, &load.0.id),
            )
        },
    );
    let notes = if authored.is_empty() {
        boot_field_notes()
    } else {
        authored
    };
    // Destination context where there is any: a note from a lesson this
    // scenario teaches is about what the player is about to be asked to do. A
    // scenario no lesson points at - a campaign chapter, a mod's own arena -
    // has none, and falls back to the whole set rather than saying nothing.
    let note = rotation.pick_preferred(&destination, &notes, note_roll(&time));
    let screen = commands
        .spawn((
            Name::new("Scenario Loading Screen"),
            ScenarioLoadScreenMarker { started },
            // Dies with gameplay: backing out to the menu mid-load must not leave
            // the panel over the front door.
            DespawnOnExit(GameStates::Playing),
            // Above every modal a run can raise: a load requested from a paused
            // outcome frame draws over all of them.
            GlobalZIndex(LOADING_Z),
            // Deliberately NOT a modal blocker: the panel is up for a handful of
            // frames and swallowing a click in that window is worse than letting
            // one through to a screen the player cannot see anyway.
            Pickable::IGNORE,
            loading_panel("LOADING SCENARIO", ui_font_handle(ui_font), note, &theme),
        ))
        .id();
    // A Load keeps its world held until the panel is gone, so the first
    // frame the player sees is the restored one.
    #[cfg(not(target_arch = "wasm32"))]
    commands.entity(screen).insert(WorldResumeCoverMarker);
    #[cfg(target_arch = "wasm32")]
    let _ = screen;
}

/// Take the scenario screen down once the swap is done: at once when the load
/// was REFUSED, and otherwise never while the scenario is still spawning or its
/// art is still loading, and then after the minimum dwell on the first frame
/// back under [`SCENARIO_SETTLED_DELTA`], or at the hard cap.
///
/// The spawn gate ([`EventWorld::is_settling`]) makes the panel and the script
/// gate ONE fact: the scenario engine holds every handler while its queued
/// objects are still landing, and the panel says so on screen for exactly that
/// long. [`ScenarioPreload`] is the same bargain for the scenario's glTF, which
/// is resolved at load so a hull that first appears mid-mission is not still
/// wearing placeholder art when it does. [`WorldResumeProgress`] is the same
/// bargain again for a Load's saved window and transients: the resource exists
/// until `nova_world_base` has put them back. The Load keeps its clocks held
/// while this panel stands ([`WorldResumeCoverMarker`]), so the frame it comes
/// down on shows the restored world and the next one plays its first tick. All
/// three are checked BEFORE the cap on purpose - the cap exists for a machine
/// that never gets smooth again, not for a scene that is legitimately big -
/// and all three are finite: the spawn queue always makes progress, the warm-up
/// carries its own deadline, and a Load past
/// [`WORLD_RESUME_SECONDS_MAX`](nova_world_base::prelude::WORLD_RESUME_SECONDS_MAX)
/// is refused rather than held forever. Optional, so a rig without the
/// scenario engine (the boot screen's own tests) dismisses on the frame rule
/// alone.
///
/// Reads `Time<Real>` for both the dwell and the settle test - a load can be
/// requested from a paused outcome frame, where the virtual clock is stopped and
/// the panel would never come down.
fn dismiss_scenario_load_screen(
    mut commands: Commands,
    time: Res<Time<Real>>,
    event_world: Option<Res<NovaEventWorld>>,
    preload: Option<Res<ScenarioPreload>>,
    #[cfg(not(target_arch = "wasm32"))] world_resume: Option<Res<WorldResumeProgress>>,
    failure: Option<Res<ScenarioStartFailure>>,
    q_screen: Query<(Entity, &ScenarioLoadScreenMarker)>,
) {
    // A REFUSED scenario has nothing to load. The panel comes down on the spot,
    // before any dwell: what is underneath it is the FAILED TO START report,
    // a dead end with one button on it, and a full-screen LOADING panel over
    // that both hides the report and swallows the click that is the way out.
    if failure.is_some_and(|failure| failure.0.is_some()) {
        for (entity, _) in &q_screen {
            commands.entity(entity).despawn();
        }
        return;
    }
    if event_world.is_some_and(|world| world.is_settling())
        || preload.is_some_and(|preload| preload.is_pending())
    {
        return;
    }
    #[cfg(not(target_arch = "wasm32"))]
    if world_resume.is_some() {
        return;
    }
    let now = time.elapsed_secs();
    let delta = time.delta_secs();
    for (entity, screen) in &q_screen {
        let held = now - screen.started;
        let settled = held >= SCENARIO_MIN_DWELL && delta <= SCENARIO_SETTLED_DELTA;
        if settled || held >= SCENARIO_MAX_DWELL {
            commands.entity(entity).despawn();
        }
    }
}

/// Drive the indeterminate animation on whichever screen is up: blink the
/// block cursor, march the dots (0..=3), sweep the block along its
/// track, and show the [`WorldResumeProgress`] line while it exists (empty
/// otherwise - the boot screen never has it).
///
/// Time-driven, no progress tracking, so it needs no per-collection wiring. The
/// clock is [`Time<Real>`]: see the module docs for why the virtual one cannot
/// be used, and the sweep is derived from ABSOLUTE elapsed time rather than
/// accumulated deltas so a stalled frame moves it by what the stall cost.
fn animate_loading_screen(
    time: Res<Time<Real>>,
    #[cfg(not(target_arch = "wasm32"))] world_resume: Option<Res<WorldResumeProgress>>,
    mut q_cursor: Query<&mut Visibility, With<LoadingCursorMarker>>,
    mut q_dots: Query<&mut Text, With<LoadingDotsMarker>>,
    mut q_sweep: Query<&mut Node, With<LoadingSweepMarker>>,
    mut q_resume_line: Query<
        &mut Text,
        (With<LoadingResumeLineMarker>, Without<LoadingDotsMarker>),
    >,
) {
    let elapsed = time.elapsed_secs();

    let cursor_on = ((elapsed / CURSOR_BLINK_SECS) as u32).is_multiple_of(2);
    let vis = if cursor_on {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    for mut visibility in &mut q_cursor {
        visibility.set_if_neq(vis);
    }

    let dots = ".".repeat((elapsed / DOTS_MARCH_SECS) as usize % 4);
    for mut text in &mut q_dots {
        if text.0 != dots {
            text.0 = dots.clone();
        }
    }

    // Ping-pong across the free travel: 0 -> 1 -> 0 over one cycle.
    let phase = (elapsed / SWEEP_CYCLE_SECS).fract();
    let travel = (phase * 2.0 - 1.0).abs();
    let left = Val::Px((SWEEP_TRACK.x - SWEEP_BLOCK_W) * (1.0 - travel));
    for mut node in &mut q_sweep {
        node.left = left;
    }

    #[cfg(not(target_arch = "wasm32"))]
    let resume_text = world_resume.map_or_else(String::new, |progress| {
        format!("RESTORING SECTORS {} / {}", progress.live, progress.desired)
    });
    #[cfg(target_arch = "wasm32")]
    let resume_text = String::new();
    for mut text in &mut q_resume_line {
        if text.0 != resume_text {
            text.0 = resume_text.clone();
        }
    }
}

/// Despawn the boot loading screen and its camera at `OnEnter(Loaded)`, before
/// the menu/gameplay handoff spawns its own camera.
fn despawn_loading_screen(
    mut commands: Commands,
    q_screen: Query<Entity, With<LoadingScreenMarker>>,
    q_camera: Query<Entity, With<LoadingScreenCameraMarker>>,
) {
    for entity in &q_screen {
        commands.entity(entity).despawn();
    }
    for entity in &q_camera {
        commands.entity(entity).despawn();
    }
}

/// Which platform the fatal report is speaking to. The two differ in what the
/// player can actually DO about it, so the screen asks rather than assumes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailurePlatform {
    /// A desktop build: the game owns its window, so it can offer to close it.
    Native,
    /// A web build: there is no window to quit, and the fix is the browser's
    /// or the host's. Offering a Quit button here would be a button that lies.
    Web,
}

impl FailurePlatform {
    /// What this build is. The one place the `cfg` is read, so a caller can
    /// build either presentation for inspection.
    pub fn current() -> Self {
        if cfg!(target_arch = "wasm32") {
            Self::Web
        } else {
            Self::Native
        }
    }

    /// What the screen tells the player to do, which is all this platform can
    /// actually offer.
    fn advice(self) -> &'static str {
        match self {
            Self::Native => {
                "Verify the installed files, then start the game again. If the problem stays, \
                 report it with the log next to this build."
            }
            Self::Web => {
                "Reload the page to try again. If the problem stays, the deployment is missing \
                 files - report it to whoever hosts this build."
            }
        }
    }
}

/// The `Name` of the report's root, so an inspecting range can find it.
pub const FAILURE_SCREEN: &str = "Asset Failure Screen";
/// The `Name` of the report's Quit button (native only).
pub const FAILURE_QUIT_BUTTON: &str = "Asset Failure Quit Button";
/// The `Name` of the report's platform advice line.
pub const FAILURE_ADVICE: &str = "Asset Failure Advice";

/// Draw the unrecoverable-failure report at `OnEnter(GameAssetsStates::Failed)`.
///
/// It takes over from the loading animation, which claims work is still going
/// on when nothing is left to wait for. The screen reads
/// [`FatalAssetFailure`] for what to say and assumes nothing loaded: its own
/// camera when boot failed before [`GameAssetsStates::Loading`] ever spawned
/// one, and the engine's default face when the UI font is the thing that
/// failed.
fn spawn_asset_failure_screen(
    mut commands: Commands,
    failure: Option<Res<FatalAssetFailure>>,
    ui_font: Option<Res<UiFont>>,
    theme: Res<ActiveUiTheme>,
    q_screen: Query<Entity, With<LoadingScreenMarker>>,
    q_camera: Query<(), With<LoadingScreenCameraMarker>>,
) {
    for entity in &q_screen {
        commands.entity(entity).despawn();
    }
    if q_camera.is_empty() {
        commands.spawn((
            Name::new("LoadingScreenCamera"),
            LoadingScreenCameraMarker,
            Camera2d,
        ));
    }

    let boot = failure.as_ref().is_some_and(|failure| failure.boot);
    let detail = failure.as_ref().map_or_else(
        || "A required asset did not load.".to_string(),
        |failure| failure.detail.clone(),
    );
    // A BOOT failure is the UI font itself failing to load, so the screen that
    // reports it cannot be drawn in it.
    let font = if boot {
        Handle::default()
    } else {
        ui_font_handle(ui_font)
    };

    spawn_failure_report(
        &mut commands,
        FailurePlatform::current(),
        &detail,
        font,
        &theme,
    );
}

/// Spawn the fatal report for `platform` and return its root.
///
/// Public so a correctness range can build BOTH presentations on one host and
/// inspect them; the game itself only ever spawns [`FailurePlatform::current`].
/// The font can be the engine default. The shared UI theme can paint the report
/// even if content could not load.
pub fn spawn_failure_report(
    commands: &mut Commands,
    platform: FailurePlatform,
    detail: &str,
    font: Handle<Font>,
    theme: &ActiveUiTheme,
) -> Entity {
    let detail = detail.to_string();
    commands
        .spawn((
            Name::new(FAILURE_SCREEN),
            AssetFailureScreenMarker,
            // Terminal, and over everything: above the scenario loading screen,
            // which is the highest layer a run can otherwise raise.
            GlobalZIndex(FATAL_Z),
            // Nothing behind this is worth clicking.
            Pickable {
                should_block_lower: true,
                is_hoverable: false,
            },
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                row_gap: Val::Px(18.0),
                padding: UiRect::all(Val::Px(32.0)),
                ..default()
            },
            loading_fill(theme, UiColorType::Background),
        ))
        .with_children(|parent| {
            parent.spawn((
                Name::new("Asset Failure Banner"),
                loading_text("ASSET FAILURE", 44.0, UiColorType::Danger, &font, theme),
            ));
            parent.spawn((
                Name::new("Asset Failure Detail"),
                loading_text(&detail, 20.0, UiColorType::TextBody, &font, theme),
                // A wrapped line reads as one centred block under the banner,
                // not as a ragged paragraph pinned to the left of the screen.
                TextLayout::justify(Justify::Center),
                Node {
                    max_width: Val::Px(760.0),
                    ..default()
                },
            ));
            parent.spawn((
                Name::new(FAILURE_ADVICE),
                loading_text(platform.advice(), 16.0, UiColorType::Accent, &font, theme),
                TextLayout::justify(Justify::Center),
                Node {
                    max_width: Val::Px(760.0),
                    ..default()
                },
            ));
            if platform == FailurePlatform::Native {
                parent.spawn((
                    Name::new(FAILURE_QUIT_BUTTON),
                    quit_button(&font, theme),
                    bevy::ui_widgets::observe(on_failure_quit),
                ));
            }
        })
        .id()
}

/// The native failure report's Quit button uses only theme palette colors
/// and the report's font, which may be the engine default.
fn quit_button(font: &Handle<Font>, theme: &ActiveUiTheme) -> impl Bundle {
    (
        bevy::ui_widgets::Button,
        Node {
            padding: UiRect::axes(Val::Px(24.0), Val::Px(10.0)),
            border: UiRect::all(Val::Px(2.0)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        BorderColor::all(theme.color(UiColorType::Text)),
        ThemedBorder::new(UiColorType::Text),
        loading_fill(theme, UiColorType::Background),
        children![loading_text("QUIT", 20.0, UiColorType::Text, font, theme)],
    )
}

/// Leave the game. Reachable only from the native presentation, which is the
/// only one that spawns the button: a web build has no window to close.
fn on_failure_quit(_activate: On<bevy::ui_widgets::Activate>, mut exit: MessageWriter<AppExit>) {
    exit.write(AppExit::Success);
}

#[cfg(test)]
mod tests {
    use bevy::state::app::StatesPlugin;
    use nova_scenario::prelude::{
        InterfaceFeatureType, ScenarioConfig, ScenarioStartFailureReport, ScenarioWorldType,
    };
    use nova_training::prelude::{Lesson, LessonCategory, LessonMedia};
    use nova_ui::{
        theme::{
            base::{hardware_theme, phosphor_theme},
            GameUiThemes, SelectedUiTheme, HARDWARE_THEME_ID, PHOSPHOR_THEME_ID,
        },
        NovaUiPlugin,
    };

    use super::*;

    #[test]
    fn loading_theme_uses_saved_hardware_before_the_content_merge_and_repaints() {
        let mut app = themed_screen_app();
        // Startup publishes the saved id before the asset collection is ready.
        app.add_systems(Startup, |mut selected: ResMut<SelectedUiTheme>| {
            selected.0 = HARDWARE_THEME_ID.to_string();
        });
        app.world_mut()
            .resource_mut::<NextState<GameAssetsStates>>()
            .set(GameAssetsStates::Loading);
        app.update();
        assert!(app.world().resource::<GameUiThemes>().0.is_empty());
        assert_eq!(
            app.world().resource::<ActiveUiTheme>().id(),
            HARDWARE_THEME_ID
        );
        let boot = assert_loading_theme::<LoadingScreenMarker>(&mut app, "NOVA OS");

        let mut hardware = hardware_theme();
        hardware.palette.background = Some("#101820".to_string());
        hardware.palette.text = Some("#ffe0c0".to_string());
        app.insert_resource(GameUiThemes(vec![phosphor_theme(), hardware]));
        app.update();
        assert_eq!(
            app.world()
                .resource::<ActiveUiTheme>()
                .color(UiColorType::Text),
            Color::srgb_u8(255, 224, 192),
        );
        assert_eq!(
            assert_loading_theme::<LoadingScreenMarker>(&mut app, "NOVA OS"),
            boot,
            "the existing boot panel repaints without a respawn",
        );
    }

    #[test]
    fn loading_theme_paints_scenario_and_asset_failure_for_both_skins() {
        for id in [HARDWARE_THEME_ID, PHOSPHOR_THEME_ID] {
            let mut app = themed_screen_app();
            app.insert_resource(GameUiThemes(vec![phosphor_theme(), hardware_theme()]));
            app.insert_resource(SelectedUiTheme(id.to_string()));
            app.world_mut()
                .resource_mut::<NextState<GameStates>>()
                .set(GameStates::Playing);
            app.update();
            assert_eq!(app.world().resource::<ActiveUiTheme>().id(), id);

            app.world_mut().trigger(LoadScenario::strict(scenario()));
            app.update();
            assert_loading_theme::<ScenarioLoadScreenMarker>(&mut app, "LOADING SCENARIO");

            app.world_mut()
                .resource_mut::<NextState<GameAssetsStates>>()
                .set(GameAssetsStates::Failed);
            app.update();
            assert_panel_ink::<AssetFailureScreenMarker>(
                &mut app,
                "ASSET FAILURE",
                UiColorType::Danger,
            );
            assert_text_ink(
                &mut app,
                "A required asset did not load.",
                UiColorType::TextBody,
            );
        }
    }

    fn themed_screen_app() -> App {
        let mut app = screen_app();
        app.add_plugins((bevy::input::InputPlugin, NovaUiPlugin));
        app
    }

    fn assert_loading_theme<M: Component>(app: &mut App, heading: &str) -> Entity {
        let root = assert_panel_ink::<M>(app, heading, UiColorType::Text);
        assert_text_ink(app, "LOADING", UiColorType::TextBody);
        assert_text_ink(app, CURSOR_GLYPH, UiColorType::Text);
        assert_text_ink(app, "FIELD NOTE", UiColorType::TextMuted);
        let theme = app.world().resource::<ActiveUiTheme>();
        let track = theme.color(UiColorType::SurfaceLit);
        let sweep = theme.color(UiColorType::Accent);
        let world = app.world_mut();
        let (fill, parent) = world
            .query_filtered::<(&BackgroundColor, &ChildOf), With<LoadingSweepMarker>>()
            .single(world)
            .expect("one sweep block");
        assert_eq!(fill.0, sweep);
        assert_eq!(
            world.get::<BackgroundColor>(parent.parent()).unwrap().0,
            track
        );
        root
    }

    fn assert_panel_ink<M: Component>(app: &mut App, heading: &str, ink: UiColorType) -> Entity {
        let expected = app
            .world()
            .resource::<ActiveUiTheme>()
            .color(UiColorType::Background);
        let world = app.world_mut();
        let (root, background) = world
            .query_filtered::<(Entity, &BackgroundColor), With<M>>()
            .single(world)
            .expect("one panel");
        assert_eq!(background.0, expected);
        assert_text_ink(app, heading, ink);
        root
    }

    fn assert_text_ink(app: &mut App, label: &str, ink: UiColorType) {
        let expected = app.world().resource::<ActiveUiTheme>().color(ink);
        let world = app.world_mut();
        let (_, color) = world
            .query::<(&Text, &TextColor)>()
            .iter(world)
            .find(|(text, _)| text.0 == label)
            .unwrap_or_else(|| panic!("missing loading label {label:?}"));
        assert_eq!(color.0, expected, "{label}");
    }

    /// Live-tree test: walking the asset states must SPAWN the boot loading
    /// screen + its camera when entering `Loading`, and DESPAWN both when
    /// entering `Loaded`. Runs the real plugin systems (would fail if spawn or
    /// despawn were a no-op).
    #[test]
    fn loading_screen_spawns_in_loading_and_despawns_on_loaded() {
        let mut app = screen_app();

        app.update();
        assert_eq!(
            count::<LoadingScreenMarker>(&mut app),
            0,
            "loading screen must not exist before Loading"
        );

        app.world_mut()
            .resource_mut::<NextState<GameAssetsStates>>()
            .set(GameAssetsStates::Loading);
        app.update();
        assert_eq!(
            count::<LoadingScreenMarker>(&mut app),
            1,
            "loading screen must spawn on OnEnter(Loading)"
        );
        assert_eq!(
            count::<LoadingScreenCameraMarker>(&mut app),
            1,
            "loading screen camera must spawn on OnEnter(Loading)"
        );

        app.world_mut()
            .resource_mut::<NextState<GameAssetsStates>>()
            .set(GameAssetsStates::Loaded);
        app.update();
        assert_eq!(
            count::<LoadingScreenMarker>(&mut app),
            0,
            "loading screen must despawn on OnEnter(Loaded)"
        );
        assert_eq!(
            count::<LoadingScreenCameraMarker>(&mut app),
            0,
            "loading screen camera must despawn on OnEnter(Loaded)"
        );
    }

    /// The terminal state replaces the animation with the report: no panel
    /// claiming work is still happening, a camera to draw on even though
    /// `Loading` never ran, and the failure's own words on screen.
    #[test]
    fn the_failed_state_replaces_the_animation_with_a_report() {
        let mut app = screen_app();
        app.world_mut()
            .resource_mut::<NextState<GameAssetsStates>>()
            .set(GameAssetsStates::Loading);
        app.update();

        app.world_mut().insert_resource(FatalAssetFailure {
            detail: "the base game's assets did not load".to_string(),
            boot: false,
        });
        app.world_mut()
            .resource_mut::<NextState<GameAssetsStates>>()
            .set(GameAssetsStates::Failed);
        app.update();

        assert_eq!(
            count::<LoadingScreenMarker>(&mut app),
            0,
            "the indeterminate animation must not survive the failure"
        );
        assert_eq!(
            count::<AssetFailureScreenMarker>(&mut app),
            1,
            "the failure report must be up"
        );
        assert_eq!(
            count::<LoadingScreenCameraMarker>(&mut app),
            1,
            "exactly one camera draws the report"
        );
        assert!(
            texts(&mut app)
                .iter()
                .any(|text| text.contains("the base game's assets did not load")),
            "the report says what failed: {:?}",
            texts(&mut app)
        );
    }

    /// A `Boot` failure is the UI FONT failing, so the report cannot be drawn
    /// in it: it falls back to the engine's default face.
    #[test]
    fn a_boot_failure_reports_in_the_default_font() {
        let mut app = screen_app();
        app.world_mut().insert_resource(FatalAssetFailure {
            detail: "the boot font did not load".to_string(),
            boot: true,
        });
        app.world_mut()
            .resource_mut::<NextState<GameAssetsStates>>()
            .set(GameAssetsStates::Failed);
        app.update();

        let fonts: Vec<FontSource> = app
            .world_mut()
            .query::<&TextFont>()
            .iter(app.world())
            .map(|font| font.font.clone())
            .collect();
        assert!(!fonts.is_empty(), "the report has text");
        assert!(
            fonts
                .iter()
                .all(|font| *font == FontSource::Handle(Handle::default())),
            "every line falls back to the default font: {fonts:?}"
        );
    }

    /// The web presentation offers no Quit: there is no window to close, and a
    /// button that did nothing would be worse than none. It says what the
    /// browser CAN do instead.
    #[test]
    fn the_web_report_offers_no_quit_action() {
        let mut app = screen_app();
        let mut commands = app.world_mut().commands();
        spawn_failure_report(
            &mut commands,
            FailurePlatform::Web,
            "the deployment is missing files",
            Handle::default(),
            &ActiveUiTheme::default(),
        );
        app.world_mut().flush();
        app.update();

        assert!(
            !names(&mut app)
                .iter()
                .any(|name| name == FAILURE_QUIT_BUTTON),
            "the web report must not offer a Quit action: {:?}",
            names(&mut app)
        );
        let advice = texts(&mut app);
        assert!(
            advice.iter().any(|text| text.contains("Reload the page")),
            "the web report tells the player what the browser can do: {advice:?}"
        );
    }

    /// ...and the native one does, because the game owns its window.
    #[test]
    fn the_native_report_offers_quit() {
        let mut app = screen_app();
        let mut commands = app.world_mut().commands();
        spawn_failure_report(
            &mut commands,
            FailurePlatform::Native,
            "a required asset did not load",
            Handle::default(),
            &ActiveUiTheme::default(),
        );
        app.world_mut().flush();
        app.update();

        assert!(
            names(&mut app)
                .iter()
                .any(|name| name == FAILURE_QUIT_BUTTON),
            "the native report offers Quit: {:?}",
            names(&mut app)
        );
    }

    /// The marching dots cycle and the sweep block MOVES as real time advances.
    /// The sweep is the load-bearing half: the dots step four times a cycle, so
    /// two frames of a stuttering load can easily land on the same dot count,
    /// while the sweep is at a different offset on every frame.
    #[test]
    fn the_indicator_moves_between_frames() {
        let mut app = screen_app();
        app.world_mut()
            .resource_mut::<NextState<GameAssetsStates>>()
            .set(GameAssetsStates::Loading);
        app.update();

        let mut dot_counts = std::collections::HashSet::new();
        let mut sweeps: Vec<f32> = Vec::new();
        for _ in 0..24 {
            std::thread::sleep(std::time::Duration::from_millis(60));
            app.update();
            dot_counts.insert(dots_text(&mut app).map(|text| text.len()));
            sweeps.push(sweep_left(&mut app).expect("the sweep block exists"));
        }

        assert!(
            dot_counts.len() >= 3,
            "marching dots should cycle through multiple lengths, saw {dot_counts:?}"
        );
        let moved = sweeps.windows(2).filter(|w| w[0] != w[1]).count();
        assert!(
            moved >= sweeps.len() - 2,
            "the sweep must be at a new offset on essentially every frame, \
             moved on {moved} of {} steps: {sweeps:?}",
            sweeps.len() - 1
        );
    }

    /// The scenario screen is a PLAYING-only cover: loading the menu's backdrop
    /// scenario must not curtain the front door.
    #[test]
    fn a_scenario_load_raises_the_screen_only_in_playing() {
        let mut app = screen_app();
        app.update();

        app.world_mut().trigger(LoadScenario::strict(scenario()));
        app.update();
        assert_eq!(
            count::<ScenarioLoadScreenMarker>(&mut app),
            0,
            "the menu's backdrop load must not raise the scenario screen"
        );

        app.world_mut()
            .resource_mut::<NextState<GameStates>>()
            .set(GameStates::Playing);
        app.update();
        app.world_mut().trigger(LoadScenario::strict(scenario()));
        app.update();
        assert_eq!(
            count::<ScenarioLoadScreenMarker>(&mut app),
            1,
            "a gameplay scenario load must raise the scenario screen"
        );

        // A second load under the same screen restarts the hold instead of
        // stacking a second panel.
        app.world_mut().trigger(LoadScenario::strict(scenario()));
        app.update();
        assert_eq!(
            count::<ScenarioLoadScreenMarker>(&mut app),
            1,
            "a re-load must not stack a second panel"
        );
    }

    /// The scenario panel reads the MERGED catalog, so an installed mod's note
    /// can come up there. It draws after the merge, unlike the boot panel, so
    /// falling back to the compiled set would silence every authored note.
    #[test]
    fn the_scenario_screen_draws_an_authored_field_note() {
        let mut app = screen_app();
        app.world_mut()
            .insert_resource(TrainingCatalog::new([lesson(
                "mod_docking",
                None,
                "A ring takes the ship at a walking pace.",
            )]));
        app.world_mut()
            .resource_mut::<NextState<GameStates>>()
            .set(GameStates::Playing);
        app.update();

        app.world_mut().trigger(LoadScenario::strict(scenario()));
        app.update();

        let drawn = texts(&mut app);
        assert!(
            drawn
                .iter()
                .any(|text| text.contains("A ring takes the ship at a walking pace.")),
            "the authored note must be the one on screen: {drawn:?}"
        );
    }

    /// Destination context: the note a player reads while a range comes up is
    /// about what that range is going to ask them to do, not a note picked at
    /// random out of the whole book.
    #[test]
    fn the_scenario_screen_prefers_a_note_about_where_it_is_going() {
        let mut app = screen_app();
        app.world_mut().insert_resource(TrainingCatalog::new([
            lesson("far_away", None, "Mass costs you turn rate."),
            lesson(
                "on_the_range",
                Some("probe"),
                "Hold the range and let it come.",
            ),
        ]));
        app.world_mut()
            .resource_mut::<NextState<GameStates>>()
            .set(GameStates::Playing);
        app.update();

        app.world_mut().trigger(LoadScenario::strict(scenario()));
        app.update();

        let drawn = texts(&mut app);
        assert!(
            drawn
                .iter()
                .any(|text| text.contains("Hold the range and let it come.")),
            "the destination's own note must be the one on screen: {drawn:?}"
        );
    }

    /// ... and a scenario no lesson teaches still gets a note. The fallback is
    /// the whole set, not an empty slot.
    #[test]
    fn a_scenario_no_lesson_teaches_still_draws_a_note() {
        let mut app = screen_app();
        app.world_mut()
            .insert_resource(TrainingCatalog::new([lesson(
                "far_away",
                Some("some_other_range"),
                "Mass costs you turn rate.",
            )]));
        app.world_mut()
            .resource_mut::<NextState<GameStates>>()
            .set(GameStates::Playing);
        app.update();

        app.world_mut().trigger(LoadScenario::strict(scenario()));
        app.update();

        let drawn = texts(&mut app);
        assert!(
            drawn
                .iter()
                .any(|text| text.contains("Mass costs you turn rate.")),
            "with no destination note the general set is the answer: {drawn:?}"
        );
    }

    /// The note is a PASSENGER on the load, not a party to it: it is drawn on a
    /// slot nothing can click, and the screen it rides on comes down on exactly
    /// the gate it came down on before there were any notes. Ownership, state
    /// and teardown - never how long any of it took.
    #[test]
    fn a_field_note_does_not_hold_the_load_or_take_a_click() {
        let mut app = screen_app();
        app.world_mut()
            .insert_resource(TrainingCatalog::new([lesson(
                "on_the_range",
                Some("probe"),
                "Hold the range and let it come.",
            )]));
        app.world_mut()
            .resource_mut::<NextState<GameStates>>()
            .set(GameStates::Playing);
        app.update();

        app.world_mut().trigger(LoadScenario::strict(scenario()));
        app.update();
        let slot = app
            .world_mut()
            .query::<(Entity, &Name)>()
            .iter(app.world())
            .find(|(_, name)| name.as_str() == "Loading Field Note")
            .map(|(entity, _)| entity)
            .expect("the note slot is on the panel");
        assert_eq!(
            app.world().get::<Pickable>(slot),
            Some(&Pickable::IGNORE),
            "a transient loading fact is not interactive"
        );

        // The SAME teardown the note-free screen has: the dwell, then a settled
        // frame. The note changes neither half.
        std::thread::sleep(std::time::Duration::from_secs_f32(SCENARIO_MIN_DWELL));
        app.update();
        app.update();
        assert_eq!(
            count::<ScenarioLoadScreenMarker>(&mut app),
            0,
            "the note must not keep the screen up past its gate"
        );
    }

    /// The screen holds for the minimum dwell and then comes down on a settled
    /// frame. Driven on the real clock, which is what the production rule reads.
    #[test]
    fn the_scenario_screen_holds_then_comes_down() {
        let mut app = screen_app();
        app.world_mut()
            .resource_mut::<NextState<GameStates>>()
            .set(GameStates::Playing);
        app.update();

        app.world_mut().trigger(LoadScenario::strict(scenario()));
        app.update();
        assert_eq!(
            count::<ScenarioLoadScreenMarker>(&mut app),
            1,
            "delivery guard: the screen went up"
        );

        // Inside the minimum dwell the screen stays, settled frames or not.
        app.update();
        assert_eq!(
            count::<ScenarioLoadScreenMarker>(&mut app),
            1,
            "the screen must not flash away inside the minimum dwell"
        );

        std::thread::sleep(std::time::Duration::from_secs_f32(SCENARIO_MIN_DWELL));
        // One update to pay the sleep as a (long, unsettled) frame delta, then
        // a short one that settles.
        app.update();
        app.update();
        assert_eq!(
            count::<ScenarioLoadScreenMarker>(&mut app),
            0,
            "past the dwell, a settled frame takes the screen down"
        );
    }

    /// A REFUSED load takes the panel straight down, inside the minimum dwell
    /// and without waiting on a settled frame. What is under it is the FAILED
    /// TO START report: a dead end with one button on it, and a full-screen
    /// LOADING panel over that hides the report and eats the click.
    #[test]
    fn a_refused_load_takes_the_scenario_screen_down_at_once() {
        let mut app = screen_app();
        app.init_resource::<ScenarioStartFailure>();
        app.world_mut()
            .resource_mut::<NextState<GameStates>>()
            .set(GameStates::Playing);
        app.update();

        app.world_mut().trigger(LoadScenario::strict(scenario()));
        app.update();
        assert_eq!(
            count::<ScenarioLoadScreenMarker>(&mut app),
            1,
            "delivery guard: the screen went up, and the dwell has not run"
        );

        app.world_mut().resource_mut::<ScenarioStartFailure>().0 =
            Some(ScenarioStartFailureReport {
                scenario_name: "Broken Chapter".to_string(),
                messages: vec!["NextScenario targets unknown scenario 'gone'".to_string()],
            });
        app.update();
        assert_eq!(
            count::<ScenarioLoadScreenMarker>(&mut app),
            0,
            "a refusal has nothing to load: the panel comes down on the spot"
        );
    }

    /// The panel and the scenario's spawn gate are ONE fact. The screen HOLDS
    /// while the scenario's queued objects are landing - past the minimum
    /// dwell, on smooth frames, and past the hard cap, which exists for a
    /// machine that never gets smooth and not for a scene that is legitimately
    /// big. It comes down on the first settled frame after the queue empties.
    /// Without the gate the panel would come down at the dwell and the player
    /// would watch the rest of the scene pop in.
    #[test]
    fn the_scenario_screen_holds_while_the_scenario_is_still_spawning() {
        let mut app = screen_app();
        app.init_resource::<NovaEventWorld>();
        app.world_mut()
            .resource_mut::<NextState<GameStates>>()
            .set(GameStates::Playing);
        app.update();

        // A scenario mid-spawn: one command still queued.
        app.world_mut()
            .resource_mut::<NovaEventWorld>()
            .push_command(|_: &mut Commands| {});
        app.world_mut().trigger(LoadScenario::strict(scenario()));
        app.update();
        assert_eq!(
            count::<ScenarioLoadScreenMarker>(&mut app),
            1,
            "delivery guard: the screen went up"
        );

        // Backdate the hold well past the hard cap rather than sleeping it out:
        // both the dwell rule and the cap now say "come down", and only the
        // spawn gate is holding the panel.
        let world = app.world_mut();
        let mut q = world.query::<&mut ScenarioLoadScreenMarker>();
        for mut screen in q.iter_mut(world) {
            screen.started -= SCENARIO_MAX_DWELL * 2.0;
        }
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(
            count::<ScenarioLoadScreenMarker>(&mut app),
            1,
            "the screen holds while the scenario is still spawning, cap included"
        );

        // The queue empties (production drains it; here the teardown reset does).
        app.world_mut().resource_mut::<NovaEventWorld>().clear();
        app.update();
        assert_eq!(
            count::<ScenarioLoadScreenMarker>(&mut app),
            0,
            "a spawned-out scenario lets the screen come down"
        );
    }

    fn screen_app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin));
        app.init_state::<GameAssetsStates>();
        app.init_state::<GameStates>();
        app.add_plugins(LoadingScreenPlugin);
        app
    }

    fn scenario() -> ScenarioConfig {
        ScenarioConfig::new(
            "probe",
            "Probe",
            "sky.png".into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    }

    /// One lesson carrying one authored note, practised on `practice`.
    fn lesson(id: &str, practice: Option<&str>, note: &str) -> Lesson {
        Lesson {
            id: id.to_string(),
            category: LessonCategory::Settings,
            order: 10,
            title: "Docking".to_string(),
            media: LessonMedia::Image {
                image: "dep://base/training/start_welcome.png".into(),
                alt: "a hull on the ring".to_string(),
            },
            body: "A short body, the length the box is built for.".to_string(),
            actions: vec![],
            wiki_path: "wiki/docking".to_string(),
            practice: practice.map(ToString::to_string),
            proven_by: vec![],
            field_notes: vec![note.to_string()],
        }
    }

    fn count<M: Component>(app: &mut App) -> usize {
        app.world_mut()
            .query_filtered::<(), With<M>>()
            .iter(app.world())
            .count()
    }

    fn texts(app: &mut App) -> Vec<String> {
        app.world_mut()
            .query::<&Text>()
            .iter(app.world())
            .map(|text| text.0.clone())
            .collect()
    }

    fn names(app: &mut App) -> Vec<String> {
        app.world_mut()
            .query::<&Name>()
            .iter(app.world())
            .map(|name| name.to_string())
            .collect()
    }

    fn dots_text(app: &mut App) -> Option<String> {
        app.world_mut()
            .query_filtered::<&Text, With<LoadingDotsMarker>>()
            .iter(app.world())
            .next()
            .map(|t| t.0.clone())
    }

    fn sweep_left(app: &mut App) -> Option<f32> {
        app.world_mut()
            .query_filtered::<&Node, With<LoadingSweepMarker>>()
            .iter(app.world())
            .next()
            .and_then(|node| match node.left {
                Val::Px(px) => Some(px),
                _ => None,
            })
    }
}
