//! Target inset: a corner HUD panel showing a live, magnified render-to-texture
//! close-up of the locked body - a ship, torpedo or asteroid
//! flagged [`InsetZoomable`], but not a nav beacon - so the player can see which
//! section the fine-lock is selecting (and watch it take damage / explode
//! scope-style) instead of squinting at sub-pixel markers at range.
//!
//! Three pieces, all thin consumers of the existing targeting state
//! (input/targeting/) - this module adds no new targeting mechanics:
//!
//! - A second `Camera3d` that renders the live scene into an `Image` via the
//!   standalone [`RenderTarget`] component (the Bevy 0.19 RTT path, distinct
//!   from a second window-targeting camera, which blacks out the scene). RTT
//!   coexists with the main camera's per-camera post-processing + skybox and
//!   trips none of the marker-filtered `Single<Camera>` queries.
//! - A corner [`ImageNode`] panel showing that texture, spawned with the player
//!   HUD (hud/mod.rs observers) and shown whenever a live lock exists.
//! - An in-scene tinted overlay on the fine-locked section, so the selection
//!   reads in BOTH the main view and the inset with no projection code.
//!
//! INSET-ON-LOCK: one slot shows a live [`CombatLock`] target, else a live
//! [`TravelLock`] target. The inset reads both locks and writes neither.
//! During a radar sweep the panel is the VIEWFINDER. The focus dwell gates
//! only the component fine-lock. A lock on a non-zoomable body (beacon) holds
//! the panel with the NO-SIGNAL overlay instead of blinking, and a combat
//! beacon keeps the slot from a framable travel target. The frame color +
//! armed corner ticks carry the weapons-safety state. The camera is posed
//! each frame on the shown target's [`live_structure_anchor`] from a
//! scope-like player-relative bearing.

use avian3d::prelude::{ColliderAabb, ComputedCenterOfMass, LinearVelocity, Sensor};
use bevy::{camera::RenderTarget, light::NotShadowCaster, prelude::*};
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;
use nova_ui::{
    prelude::{bottom_edge_px, StatusBarRootMarker, HUD_FRONT_Z},
    theme::{combat, ActiveUiTheme, UiColorType},
    widget::{metrics, ThemedRadius, UiText},
};

use crate::{
    hud_keep_out::{KeepOut, KeepOutExitType},
    prelude::*,
    torpedo_target::{closing_line, closing_speed, distance_line},
};

/// The `target_inset_hud` spawner, the inset camera, caption, highlight and kill-cam components,
/// and `TargetInsetHudPlugin`.
pub mod prelude {
    pub use super::{
        target_inset_hud, InsetZoomable, TargetInsetArmedTickMarker, TargetInsetCameraMarker,
        TargetInsetCaptionMarker, TargetInsetDestroyedFlashMarker, TargetInsetHighlightAssets,
        TargetInsetHighlightMarker, TargetInsetHudMarker, TargetInsetHudPlugin, TargetInsetKillCam,
        TargetInsetLastFramed, TargetInsetNeutralizedFlashMarker, TargetInsetNoSignalMarker,
        TargetInsetRenderTarget,
    };
}

/// Opt-in flag for bodies the target inset is allowed to scope: the lockable
/// physical/combat bodies (ships, committed torpedoes, asteroids), but NOT nav
/// beacons - a waypoint is not worth a close-up. Authored by observers on the
/// kind markers
/// (SpaceshipRootMarker, TorpedoTargetChosen) and on asteroids in nova_scenario.
#[derive(Component, Debug, Clone, Reflect)]
pub struct InsetZoomable;

/// On-screen size (px) of the inset panel.
const INSET_PANEL_PX: f32 = 256.0;

/// Square resolution (px) of the offscreen render texture: the panel's own
/// size. The inset renders the whole scene a second time, and it used to do it
/// at 512 into a 256 panel - four times the pixels, every one of them thrown
/// away by the downscale.
const INSET_TEXTURE_PX: u32 = INSET_PANEL_PX as u32;

/// Panel inset from the screen's right edge (px): the HUD's screen edge inset,
/// the keybind dock's too.
const INSET_MARGIN_PX: f32 = metrics::GAP_XL;

/// Panel inset from the screen's top edge (px) when nothing is above it -
/// the same inset it keeps from the right edge, so an unoccupied corner reads
/// square. The live answer comes from measuring the status bar; this is the
/// floor.
const INSET_TOP_MIN_PX: f32 = INSET_MARGIN_PX;

/// Clear space (px) between the status bar's live bottom edge and the panel.
/// Matches the bar's own item margin, so the panel sits under the row the way
/// the row's items sit beside each other. A hand-read 44 px held only for the
/// one-item bar that happened to be up there.
const INSET_STATUS_GAP_PX: f32 = metrics::GAP_S;

/// Panel border thickness (px).
const INSET_BORDER_PX: f32 = 2.0;

/// Panel border tint while the weapons are HOT: the hot-metal lock red the
/// component markers use (`hud/component_lock.rs` MARKER_SELECTED_COLOR), so
/// the inset reads as part of the targeting family. The frame carries the
/// safety state: this red + the armed corner ticks while hot, the neutral
/// tint below while safe.
const INSET_BORDER_HOT_COLOR: Color = combat::at(combat::HOT, 0.95);

/// Panel border tint while the weapons are SAFE: quiet steel.
const INSET_BORDER_SAFE_COLOR: Color = Color::srgba(0.65, 0.7, 0.75, 0.8);

/// Armed corner tick size and thickness (px): four bars that appear at the
/// panel corners while the weapons are hot - the SHAPE half of the
/// shape+color redundancy (colorblind-safe).
const INSET_TICK_LEN_PX: f32 = 16.0;
const INSET_TICK_THICK_PX: f32 = 4.0;

/// How far a tick stands off the panel edge it hugs.
const INSET_TICK_OFFSET_PX: f32 = 2.0;

/// The caption's left offset: past the bottom-left tick's arm (its offset plus
/// its length) and a 2 px gap, so the caption never covers the armed corner.
const INSET_CAPTION_LEFT_PX: f32 = INSET_TICK_OFFSET_PX + INSET_TICK_LEN_PX + 2.0;

/// The caption slab's alpha. Denser than a HUD chip's: a chip sits over
/// space, the caption over the lit hull in the viewfinder image, where the
/// chip fill left red text on pale plating.
const INSET_CAPTION_FILL_ALPHA: f32 = 0.85;

/// Faction-line colors: the relation palette the retired reticle tint used,
/// now living on the inset's rich surface.
const FACTION_HOSTILE_COLOR: Color = nova_ui::theme::semantic::THREAT;
const FACTION_OWN_COLOR: Color = nova_ui::theme::semantic::ALLY;
const FACTION_NEUTRAL_COLOR: Color = nova_ui::theme::semantic::NEUTRAL;

/// Locked-target defeat confirmation. It lives inside the target inset instead
/// of screen center, where the combat bracket and section markers already carry
/// the player's aim.
const NEUTRALIZED_FLASH_SECS: f32 = 1.4;
const CONFIRMATION_FADE_SECS: f32 = 0.4;
/// The confirmation legends take the theme's own accents rather than a hex:
/// the two systems below fade them every frame, so they read the live theme
/// and the backdrop tints stay literal (they are near-black washes tuned to the
/// inset, not palette colours).
fn neutralized_flash_color(theme: &ActiveUiTheme) -> Color {
    theme.color(UiColorType::Text)
}
const NEUTRALIZED_FLASH_BACKDROP: Color = Color::srgba(0.0, 0.04, 0.01, 0.9);
fn destroyed_flash_color(theme: &ActiveUiTheme) -> Color {
    theme.color(UiColorType::Accent)
}
const DESTROYED_FLASH_BACKDROP: Color = Color::srgba(0.05, 0.025, 0.0, 0.92);

/// NO-SIGNAL overlay: shown when a combat lock exists on a body the
/// inset cannot scope (a beacon - lockable, never zoomable), so the panel
/// holds steady instead of blinking during a sweep across it. Text-free: a
/// near-opaque dark cover with a pulsing hollow square.
const NO_SIGNAL_COVER_COLOR: Color = Color::srgba(0.02, 0.02, 0.035, 0.96);
const NO_SIGNAL_PULSE_HZ: f32 = 1.6;
const NO_SIGNAL_BOX_PX: f32 = 48.0;

/// Inset camera background (no skybox on the inset: a dark clear makes the
/// locked ship stand out, and avoids plumbing the scenario cubemap handle into
/// gameplay). A deep near-black blue.
const INSET_CLEAR_COLOR: Color = Color::srgb(0.02, 0.02, 0.035);

/// Half the size of a section's unit box (`Collider::cuboid(1,1,1)` /
/// `Cuboid::new(1,1,1)`, sections/base_section.rs): the framing radius pads the
/// section-center spread by this so the hull edge, not its center, frames.
const SECTION_HALF_EXTENT: f32 = 0.5;

/// Camera pull-back as a multiple of the target's framing radius: how much of
/// the panel the ship fills. A feel knob.
const INSET_FRAME_PADDING: f32 = 2.2;

/// Floor on the inset camera distance (world units), so a tiny single-section
/// wreck does not clip into the near plane. A feel knob.
const INSET_MIN_DISTANCE: f32 = 6.0;

/// Camera elevation as a fraction of its distance: a slight top-down tilt so
/// the hull reads instead of an edge-on silhouette. A feel knob.
const INSET_ELEVATION: f32 = 0.3;

/// Scale of the highlight shell around the selected section's unit box:
/// slightly larger so it reads as an outline around the section rather than
/// replacing it. A feel knob.
const HIGHLIGHT_SCALE: f32 = 1.14;

/// Marker for the inset panel root (the `ImageNode`).
#[derive(Component, Debug, Clone, Reflect)]
pub struct TargetInsetHudMarker;

/// Marker for the NO-SIGNAL overlay child.
#[derive(Component, Debug, Clone, Reflect)]
pub struct TargetInsetNoSignalMarker;

/// Marker for the pulsing hollow square inside the NO-SIGNAL overlay.
#[derive(Component, Debug, Clone, Reflect)]
struct TargetInsetNoSignalPulseMarker;

/// Marker for one armed corner tick (four exist; visible while hot).
#[derive(Component, Debug, Clone, Reflect)]
pub struct TargetInsetArmedTickMarker;

/// Marker for the viewfinder's target-details caption: the shown target's
/// name, then its `DST` and `CLS` line. A combat target adds a combat-state or
/// relation tag and takes the relation color; a travel target stays quiet.
#[derive(Component, Debug, Clone, Reflect)]
pub struct TargetInsetCaptionMarker;

/// Brief confirmation shown over the inset when its locked target becomes a
/// neutralized wreck.
#[derive(Component, Debug, Clone, Reflect)]
pub struct TargetInsetNeutralizedFlashMarker {
    /// Seconds left before the confirmation hides.
    pub remaining: f32,
}

/// `DESTROYED` ribbon shown for the duration of a confirmed kill cam.
#[derive(Component, Debug, Clone, Reflect)]
pub struct TargetInsetDestroyedFlashMarker;

/// Records that the framed target crossed the physical destruction seam. A
/// missing entity without this proof is cleanup, not a kill-cam trigger.
#[derive(Component, Debug, Clone, Copy, Reflect)]
struct TargetInsetDestroyedTarget(Entity);

/// The panel's memory of the last camera-framed target and pose - the kill
/// cam's source material. Lives ON the panel entity (not a Local), so a
/// HUD respawn starts clean and a player-death teardown takes it along.
#[derive(Component, Debug, Clone, Reflect)]
pub struct TargetInsetLastFramed {
    /// The target that was framed.
    pub target: Entity,
    /// The camera pose it was framed with.
    pub pose: Transform,
}

/// The kill cam: the framed target DIED,
/// so the panel holds this frozen pose while the fragments fly, then
/// closes. Presentation-only.
#[derive(Component, Debug, Clone, Reflect)]
pub struct TargetInsetKillCam {
    /// The frozen final camera pose.
    pub pose: Transform,
    /// Seconds of linger left.
    pub remaining: f32,
}

/// How long the kill cam holds the final shot (seconds). A feel knob:
/// long enough to watch the fragments scatter, short enough that the
/// panel never feels stuck.
const KILL_CAM_SECS: f32 = 2.0;

/// Marker for the offscreen inset camera. Deliberately carries none of the
/// scene-camera markers (SpaceshipCameraController, ScenarioCameraMarker,
/// WASDCameraController, ScreenIndicatorCamera, SfxListenerMarker), so it trips
/// no marker-filtered `Single<Camera>` query and is not a projection/audio
/// camera - just an RTT source.
#[derive(Component, Debug, Clone, Reflect)]
pub struct TargetInsetCameraMarker;

/// Marker for the highlight overlay spawned as a child of the fine-locked
/// section.
#[derive(Component, Debug, Clone, Reflect)]
pub struct TargetInsetHighlightMarker;

/// The section a highlight overlay belongs to (its parent), so the reconcile
/// can match live overlays against the current selection.
#[derive(Component, Debug, Clone, Deref, DerefMut, Reflect)]
pub struct TargetInsetHighlightOf(pub Entity);

/// The render-target image the inset camera draws into and the panel displays.
/// `None` until the player HUD sets it up (`Assets<Image>` exists at runtime,
/// not necessarily at plugin build).
#[derive(Resource, Debug, Clone, Default, Deref, DerefMut)]
pub struct TargetInsetRenderTarget(pub Option<Handle<Image>>);

/// Shared mesh + material for the section highlight shell, built once with the
/// player HUD so the reconcile allocates nothing per selection change.
#[derive(Resource, Debug, Clone)]
pub struct TargetInsetHighlightAssets {
    /// The shared shell mesh reused for every section highlight.
    pub mesh: Handle<Mesh>,
    /// The shared shell material.
    pub material: Handle<StandardMaterial>,
}

/// The shell material: a flat translucent red wash that reads the same in the
/// main view and the inset. Double-sided with no culling so the shell tints the
/// whole section rather than showing as a one-sided plate.
///
/// UNLIT, which is the crate's convention for a world-space HUD mesh (see the
/// lib doc): a selection overlay must read identically on the lit and the
/// shadowed face of a hull, so it must not sample scene lighting. That rules
/// out `emissive` as well - it is applied inside `apply_pbr_lighting`, which
/// the unlit path skips, so an emissive here would be dead. The shell does NOT
/// bloom; dropping `unlit` to make it bloom instead makes it a per-face shaded
/// solid, which is what the flat wash exists to avoid.
pub fn highlight_material() -> StandardMaterial {
    StandardMaterial {
        base_color: combat::at(combat::LOCK, 0.22),
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        double_sided: true,
        cull_mode: None,
        ..default()
    }
}

/// Create the inset's offscreen render target at the panel's own resolution.
/// The WebGL2-safe format rule it is born with lives on
/// [`nova_gameplay::prelude::new_render_target_image`].
pub fn create_render_target(images: &mut Assets<Image>) -> Handle<Image> {
    images.add(new_render_target_image(UVec2::splat(INSET_TEXTURE_PX)))
}

/// One armed corner tick: a small bar hugging a panel corner, hidden until
/// the weapons go hot. `horizontal` picks the bar orientation;
/// `(right, bottom)` pick the corner.
fn armed_tick(horizontal: bool, right: bool, bottom: bool) -> impl Bundle {
    let (width, height) = if horizontal {
        (Val::Px(INSET_TICK_LEN_PX), Val::Px(INSET_TICK_THICK_PX))
    } else {
        (Val::Px(INSET_TICK_THICK_PX), Val::Px(INSET_TICK_LEN_PX))
    };
    let offset = Val::Px(INSET_TICK_OFFSET_PX);
    let auto = Val::Auto;
    (
        Name::new("ArmedTick"),
        TargetInsetArmedTickMarker,
        Node {
            position_type: PositionType::Absolute,
            left: if right { auto } else { offset },
            right: if right { offset } else { auto },
            top: if bottom { auto } else { offset },
            bottom: if bottom { offset } else { auto },
            width,
            height,
            ..default()
        },
        BackgroundColor(INSET_BORDER_HOT_COLOR),
        Visibility::Hidden,
    )
}

/// The shown inset panel as a rect other HUD pieces keep clear of.
///
/// Read from the panel's own `Node` and the view size rather than from last
/// frame's layout: the panel is a root UI node, so its containing block is the
/// whole view and `right`/`top`/`width`/`height` in px place it exactly. That
/// holds in the same frame `clear_the_status_bar` moves it, and needs no
/// layout pass in a unit test.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct TargetInsetKeepOut<'w, 's> {
    q_panel: Query<'w, 's, (&'static Node, &'static Visibility), With<TargetInsetHudMarker>>,
}

impl TargetInsetKeepOut<'_, '_> {
    /// The panel's keep-out in UI px on a `view` of that size, or `None` while
    /// the panel is hidden (or not placed in px). The panel hangs from the
    /// right screen edge, so a box under it leaves leftward, toward the screen
    /// centre: down or up would slide it along that edge, still in the corner
    /// the inset holds.
    pub(crate) fn keep_out(&self, view: Vec2) -> Option<KeepOut> {
        let (node, visibility) = self.q_panel.iter().next()?;
        if *visibility == Visibility::Hidden {
            return None;
        }
        let (Val::Px(right), Val::Px(top), Val::Px(width), Val::Px(height)) =
            (node.right, node.top, node.width, node.height)
        else {
            return None;
        };
        let left = view.x - right - width;
        Some(KeepOut {
            rect: Rect::new(left, top, left + width, top + height),
            exit: KeepOutExitType::Toward(Vec2::NEG_X),
        })
    }
}

/// The inset panel bundle: a corner-anchored node showing the render target,
/// starting Hidden (the lock-driven reconcile reveals it). `Chrome` tier +
/// `HudSelfDrivenVisibility` so it follows the HUD level yet the lock
/// reconcile owns its moment-to-moment visibility (the gravity-sphere
/// pattern). Children: the NO-SIGNAL overlay, eight armed corner
/// ticks (two per corner, an L each) and the viewfinder caption.
pub fn target_inset_hud(image: Handle<Image>) -> impl Bundle {
    (
        Name::new("TargetInsetHUD"),
        TargetInsetHudMarker,
        HudTier::Chrome,
        HudSelfDrivenVisibility,
        // Over the lock brackets, objective marks and floating chips: those are
        // spawned as the world moves, and a newer HUD root draws over an older
        // one at the same level.
        ZIndex(HUD_FRONT_Z),
        Node {
            position_type: PositionType::Absolute,
            // Top-right, below the status bar: clear of the FPS/latency row
            // (top-right), the objectives column (mid-right), the keybind
            // hints (bottom-left) and the dev inspector overlay (top-left).
            // `clear_the_status_bar` measures that row and drops `top` under
            // whatever it currently is.
            right: Val::Px(INSET_MARGIN_PX),
            top: Val::Px(INSET_TOP_MIN_PX),
            width: Val::Px(INSET_PANEL_PX),
            height: Val::Px(INSET_PANEL_PX),
            border: UiRect::all(Val::Px(INSET_BORDER_PX)),
            ..default()
        },
        // Joins the chip family's cornering (demo 2 `.tgt-zoom` is a chip with
        // a viewfinder in it, not a bare rectangle).
        ThemedRadius::control(),
        BorderColor::all(INSET_BORDER_SAFE_COLOR),
        ImageNode::new(image),
        Visibility::Hidden,
        children![
            (
                Name::new("NoSignal"),
                TargetInsetNoSignalMarker,
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(0.0),
                    top: Val::Px(0.0),
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                BackgroundColor(NO_SIGNAL_COVER_COLOR),
                Visibility::Hidden,
                children![(
                    Name::new("NoSignalPulse"),
                    TargetInsetNoSignalPulseMarker,
                    Node {
                        width: Val::Px(NO_SIGNAL_BOX_PX),
                        height: Val::Px(NO_SIGNAL_BOX_PX),
                        border: UiRect::all(Val::Px(2.0)),
                        ..default()
                    },
                    BorderColor::all(INSET_BORDER_SAFE_COLOR),
                )],
            ),
            (
                Name::new("InsetTargetDetails"),
                TargetInsetCaptionMarker,
                Text::new(""),
                TextFont::from_font_size(nova_ui::hud::CHIP_LABEL_FONT),
                UiText,
                TextColor(INSET_BORDER_SAFE_COLOR),
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(INSET_CAPTION_LEFT_PX),
                    bottom: Val::Px(metrics::GAP_S),
                    // The caption is the inset's header cell (demo 2 `.zh`):
                    // a small-caps line on the family's slab, not loose text
                    // burned into the viewfinder image. A chip's padding, so
                    // it reads as one of the family.
                    padding: UiRect::axes(Val::Px(metrics::PAD_X), Val::Px(metrics::GAP_S)),
                    ..default()
                },
                ThemedRadius::control(),
                BackgroundColor(nova_ui::hud::CHIP_FILL.with_alpha(INSET_CAPTION_FILL_ALPHA)),
            ),
            armed_tick(true, false, false),
            armed_tick(false, false, false),
            armed_tick(true, true, false),
            armed_tick(false, true, false),
            armed_tick(true, false, true),
            armed_tick(false, false, true),
            armed_tick(true, true, true),
            armed_tick(false, true, true),
            (
                Name::new("InsetDestroyedFlash"),
                TargetInsetDestroyedFlashMarker,
                Text::new("DESTROYED"),
                TextFont::from_font_size(nova_ui::hud::CHIP_FONT),
                UiText,
                TextColor(Color::NONE),
                TextLayout::justify(Justify::Center),
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(0.0),
                    top: Val::Percent(44.0),
                    width: Val::Percent(100.0),
                    padding: UiRect::vertical(Val::Px(metrics::GAP_S)),
                    ..default()
                },
                BackgroundColor(DESTROYED_FLASH_BACKDROP),
                Visibility::Hidden,
                Pickable::IGNORE,
            ),
            (
                Name::new("InsetNeutralizedFlash"),
                TargetInsetNeutralizedFlashMarker { remaining: 0.0 },
                Text::new("NEUTRALIZED"),
                TextFont::from_font_size(nova_ui::hud::CHIP_FONT),
                UiText,
                TextColor(Color::NONE),
                TextLayout::justify(Justify::Center),
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(0.0),
                    top: Val::Percent(44.0),
                    width: Val::Percent(100.0),
                    padding: UiRect::vertical(Val::Px(metrics::GAP_S)),
                    ..default()
                },
                BackgroundColor(NEUTRALIZED_FLASH_BACKDROP),
                Visibility::Hidden,
                Pickable::IGNORE,
            ),
        ],
    )
}

/// Drives the target inset: the offscreen RTT scope panel that frames the
/// combat or travel target, its details caption, armed corner ticks, NO-SIGNAL
/// cover and kill cam, plus the fine-locked section highlight.
/// Inits [`TargetInsetRenderTarget`], registers the inset types, adds the
/// [`InsetZoomable`] tagging observers, and runs `drive_inset_camera`,
/// `drive_inset_frame_state`, `pulse_no_signal` and `sync_section_highlight`
/// in Update within [`super::NovaHudSystems`].
#[derive(Default)]
pub struct TargetInsetHudPlugin;

impl Plugin for TargetInsetHudPlugin {
    fn build(&self, app: &mut App) {
        // Its pulse reads the presentation clock `NovaHudPlugin` advances.
        app.init_resource::<PresentationClock>();
        trace!("TargetInsetHudPlugin: build");

        app.init_resource::<TargetInsetRenderTarget>();
        app.register_type::<TargetInsetHudMarker>();
        app.register_type::<TargetInsetCameraMarker>();
        app.register_type::<TargetInsetHighlightMarker>();
        app.register_type::<TargetInsetHighlightOf>();
        app.register_type::<InsetZoomable>();
        app.register_type::<TargetInsetNoSignalMarker>();
        app.register_type::<TargetInsetArmedTickMarker>();
        app.register_type::<TargetInsetCaptionMarker>();
        app.register_type::<TargetInsetNeutralizedFlashMarker>();
        app.register_type::<TargetInsetDestroyedFlashMarker>();
        app.register_type::<TargetInsetDestroyedTarget>();
        app.register_type::<TargetInsetLastFramed>();
        app.register_type::<TargetInsetKillCam>();

        // Author the zoomable flag on the kinds worth scoping as they spawn
        // (ships, committed torpedoes). Asteroids get it in nova_scenario;
        // beacons deliberately never do. Observer-per-kind mirrors the
        // scenario loader's on_add_entity_with pattern.
        app.add_observer(mark_inset_zoomable::<SpaceshipRootMarker>);
        app.add_observer(mark_inset_zoomable::<TorpedoTargetChosen>);
        app.add_observer(confirm_locked_target_destroyed);

        app.add_systems(
            Update,
            (
                // `drive_inset_camera` starts and ends the kill cam through
                // Commands. The caption and the DESTROYED ribbon read that
                // component, so the sync point lets them see it the same
                // frame: no travel caption sits over a kill-cam image.
                (
                    drive_inset_camera,
                    ApplyDeferred,
                    (drive_inset_frame_state, show_confirmed_destruction),
                )
                    .chain(),
                flash_locked_target_neutralized,
                pulse_no_signal,
                sync_section_highlight,
                clear_the_status_bar,
            )
                .in_set(super::NovaHudSystems),
        );
    }
}

/// Drop the inset below the status bar's LIVE bottom edge.
///
/// The bar is bcs chrome that grows an item at a time (FPS, latency, build),
/// each 24 px tall with its own margin; a top read by hand off one item's
/// arithmetic is wrong the moment somebody adds a second row. A screen with
/// no status bar at all lets the panel sit at its own corner inset.
fn clear_the_status_bar(
    q_bar: Query<(&Node, &ComputedNode), With<StatusBarRootMarker>>,
    mut q_inset: Query<&mut Node, (With<TargetInsetHudMarker>, Without<StatusBarRootMarker>)>,
) {
    let bottom = q_bar
        .iter()
        .map(|(node, computed)| bottom_edge_px(node, computed))
        .fold(0.0f32, f32::max);
    let want = Val::Px((bottom + INSET_STATUS_GAP_PX).max(INSET_TOP_MIN_PX));
    for mut inset in &mut q_inset {
        if inset.top != want {
            inset.top = want;
        }
    }
}

/// Insert [`InsetZoomable`] on any entity that gains the kind marker `T`, so
/// the inset may scope it. Idempotent (inserting a second time is a no-op).
fn mark_inset_zoomable<T: Component>(add: On<Add<T>>, mut commands: Commands) {
    if let Ok(mut entity) = commands.get_entity(add.entity) {
        entity.insert(InsetZoomable);
    }
}

/// Record physical destruction while the runtime entity still exists. The
/// scenario event lacks the entity needed to correlate the seam with the held
/// lock, and generic despawn can also mean cleanup.
fn confirm_locked_target_destroyed(
    add: On<Add<IntegrityDestroyMarker>>,
    mut commands: Commands,
    q_player: Query<&CombatLock, With<PlayerSpaceshipMarker>>,
    q_panel: Query<(Entity, &TargetInsetLastFramed), With<TargetInsetHudMarker>>,
) {
    let target = add.entity;
    if !q_player.iter().any(|lock| lock.0 == Some(target)) {
        return;
    }
    for (panel, last) in &q_panel {
        if last.target == target {
            commands
                .entity(panel)
                .insert(TargetInsetDestroyedTarget(target));
        }
    }
}

/// The scope-like inset camera pose: sit on the line from the target toward the
/// player (so the panel shows the face the player is shooting), pulled back by
/// the framing distance and lifted a little for a readable hull angle.
fn inset_camera_pose(target_anchor: Vec3, player_anchor: Vec3, radius: f32) -> Transform {
    let bearing = (player_anchor - target_anchor)
        .try_normalize()
        .unwrap_or(Vec3::Z);
    let distance = (radius * INSET_FRAME_PADDING).max(INSET_MIN_DISTANCE);
    let eye = target_anchor + bearing * distance + Vec3::Y * (distance * INSET_ELEVATION);
    Transform::from_translation(eye).looking_at(target_anchor, Vec3::Y)
}

/// Framing radius of the target from `anchor`: the distance from the anchor to
/// the farthest corner of the body's solid-collider bounding sphere
/// ([`subtree_bounding_sphere`], which walks the subtree so a ship's section
/// colliders and a section-less torpedo/asteroid's own collider are both
/// covered). Falls back to the section half-extent when the body has no
/// collider AABB (test entities, or a body that has not built its colliders
/// yet), keeping the pose finite.
fn zoomable_framing_radius(
    target: Entity,
    anchor: Vec3,
    q_children: &Query<&Children>,
    q_aabb: &Query<&ColliderAabb, Without<Sensor>>,
) -> f32 {
    match subtree_bounding_sphere(target, q_children, q_aabb) {
        Some((center, radius)) => anchor.distance(center) + radius,
        None => SECTION_HALF_EXTENT,
    }
}

/// The inset camera bundle. Order -1 renders it before the main (order 0)
/// window camera into its own image target. Carries `PostProcessingCamera` so
/// its tonemapping/bloom look matches the main view (thruster glow, explosions);
/// no skybox (see [`INSET_CLEAR_COLOR`]).
///
/// The bloom was shot with and without at the panel's own resolution and kept.
/// It buys no damage readability - the unbloomed frame is if anything
/// crisper - but it is what makes a burning hull look the same in the inset as
/// it does in the view the inset sits on, and on a texture this size it costs
/// almost nothing. The saving that mattered was the texture, not the chain run
/// over it.
fn inset_camera_bundle(image: Handle<Image>, pose: Transform) -> impl Bundle {
    (
        Name::new("Target Inset Camera"),
        TargetInsetCameraMarker,
        Camera3d::default(),
        Camera {
            order: -1,
            clear_color: ClearColorConfig::Custom(INSET_CLEAR_COLOR),
            ..default()
        },
        RenderTarget::Image(image.into()),
        pose,
        PostProcessingCamera,
    )
}

/// The lock slot the inset shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InsetSlotType {
    /// The [`CombatLock`]: relation, neutralization and the kill cam.
    Combat,
    /// The [`TravelLock`]: quiet details only.
    Travel,
}

/// The lock the inset shows: a live combat target, else a live travel target.
/// A lock on a despawned entity counts as absent, so a stale combat lock
/// yields the travel target. A confirmed combat destruction holds the slot
/// through the kill cam in [`drive_inset_camera`] before the travel target
/// shows.
fn inset_subject(
    combat: &CombatLock,
    travel: &TravelLock,
    q_alive: &Query<Entity>,
) -> Option<(InsetSlotType, Entity)> {
    let alive = |lock: Option<Entity>| lock.filter(|target| q_alive.contains(*target));
    alive(combat.0)
        .map(|target| (InsetSlotType::Combat, target))
        .or_else(|| alive(travel.0).map(|target| (InsetSlotType::Travel, target)))
}

/// What the panel should do this frame, resolved before any side effects.
enum InsetPanelState {
    /// Live camera framing on a lock.
    Live { target: Entity, anchor: Vec3 },
    /// A lock on a non-zoomable body: panel holds with NO-SIGNAL.
    NoSignal,
    /// The framed target DIED: hold the frozen final shot.
    KillCam { pose: Transform },
    /// Nothing to show.
    Hidden,
}

/// Spawn/despawn the inset camera and show/hide the panel with the lock that
/// [`inset_subject`] selects (inset-on-lock: during a radar sweep the panel is
/// the viewfinder). The focus dwell gates only the component fine-lock. One
/// idempotent system (like the component-marker reconcile) so every ordering
/// of lock/section changes converges; folding the lifecycle and the pose
/// together avoids a one-frame default-pose flash on spawn.
///
/// Four states: no live lock (or chrome hidden) = panel hidden, camera gone;
/// lock on a zoomable, resolvable body = panel + live camera; lock on a
/// NON-zoomable body (a beacon) = panel with the NO-SIGNAL overlay, camera
/// gone; and the KILL CAM: when the framed combat target crosses
/// [`IntegrityDestroyMarker`] and then despawns - generic cleanup does not
/// count - the panel and camera hold the frozen final pose for
/// [`KILL_CAM_SECS`], filming the explosion fragments, then the slot falls to
/// the travel target or closes. A fresh framable combat lock preempts the
/// linger instantly; a travel target waits for it; hiding the HUD chrome
/// tears everything down at once. Presentation-only: no lock/safety/turret
/// state is touched.
#[expect(
    clippy::type_complexity,
    reason = "disjoint anchor/player/camera queries need explicit Without filters"
)]
fn drive_inset_camera(
    mut commands: Commands,
    time: Res<Time>,
    hud_visibility: Res<super::HudVisibility>,
    render_target: Res<TargetInsetRenderTarget>,
    q_anchor: Query<
        (
            &Transform,
            Option<&ComputedCenterOfMass>,
            Has<InsetZoomable>,
        ),
        Without<TargetInsetCameraMarker>,
    >,
    q_player: Query<
        (
            &Transform,
            Option<&ComputedCenterOfMass>,
            &CombatLock,
            &TravelLock,
        ),
        (
            With<SpaceshipRootMarker>,
            With<PlayerSpaceshipMarker>,
            Without<TargetInsetCameraMarker>,
        ),
    >,
    q_children: Query<&Children>,
    q_aabb: Query<&ColliderAabb, Without<Sensor>>,
    q_alive: Query<Entity>,
    mut q_camera: Query<(Entity, &mut Transform), With<TargetInsetCameraMarker>>,
    mut q_panel: Query<
        (
            Entity,
            &mut Visibility,
            Option<&TargetInsetLastFramed>,
            Option<&mut TargetInsetKillCam>,
            Option<&TargetInsetDestroyedTarget>,
        ),
        With<TargetInsetHudMarker>,
    >,
    mut q_no_signal: Query<
        &mut Visibility,
        (
            With<TargetInsetNoSignalMarker>,
            Without<TargetInsetHudMarker>,
        ),
    >,
) {
    let chrome = hud_visibility.shows();
    let subject = q_player
        .iter()
        .next()
        .and_then(|(_, _, combat, travel)| inset_subject(combat, travel, &q_alive))
        .filter(|_| chrome);
    // `Some((slot, target, Some(anchor)))` = camera framing;
    // `Some((slot, target, None))` = NO-SIGNAL; `None` = teardown-eligible.
    let framed = subject.map(|(slot, target)| match q_anchor.get(target) {
        Ok((transform, com, true)) => (slot, target, Some(live_structure_anchor(transform, com))),
        // Not zoomable (beacon) or unresolved: the panel holds, no camera.
        _ => (slot, target, None),
    });
    let subject_state = || match framed {
        Some((_, target, Some(anchor))) => InsetPanelState::Live { target, anchor },
        Some((_, _, None)) => InsetPanelState::NoSignal,
        None => InsetPanelState::Hidden,
    };

    let Some((panel, mut panel_visibility, last_framed, mut kill_cam, destroyed)) =
        q_panel.iter_mut().next()
    else {
        return;
    };

    let confirmed_gone = last_framed.filter(|last| {
        destroyed.is_some_and(|destroyed| destroyed.0 == last.target)
            && !q_alive.contains(last.target)
    });
    let state = if !chrome {
        // Chrome hidden: everything down at once, including a running kill cam
        // and the frame memory.
        InsetPanelState::Hidden
    } else if let Some((InsetSlotType::Combat, target, Some(anchor))) = framed {
        // A fresh framable combat lock preempts any linger immediately.
        InsetPanelState::Live { target, anchor }
    } else if let Some(kill_cam) = kill_cam.as_mut() {
        kill_cam.remaining -= time.delta_secs();
        if kill_cam.remaining > 0.0 {
            InsetPanelState::KillCam {
                pose: kill_cam.pose,
            }
        } else {
            // The linger ends: the slot falls to whatever lock is left.
            subject_state()
        }
    } else if let Some(last) = confirmed_gone {
        commands.entity(panel).insert(TargetInsetKillCam {
            pose: last.pose,
            remaining: KILL_CAM_SECS,
        });
        InsetPanelState::KillCam { pose: last.pose }
    } else {
        subject_state()
    };

    // State bookkeeping: the frame memory exists only while live-framed
    // (stale memory must not resurrect a linger later); the kill cam ends
    // whenever anything other than KillCam is showing.
    match &state {
        InsetPanelState::Live { target, .. } => {
            if kill_cam.is_some() {
                commands.entity(panel).remove::<TargetInsetKillCam>();
            }
            if destroyed.is_some_and(|destroyed| destroyed.0 != *target) {
                commands
                    .entity(panel)
                    .remove::<TargetInsetDestroyedTarget>();
            }
        }
        InsetPanelState::KillCam { .. } => {}
        InsetPanelState::NoSignal | InsetPanelState::Hidden => {
            if kill_cam.is_some() {
                commands.entity(panel).remove::<TargetInsetKillCam>();
            }
            if last_framed.is_some() {
                commands.entity(panel).remove::<TargetInsetLastFramed>();
            }
            if destroyed.is_some() {
                commands
                    .entity(panel)
                    .remove::<TargetInsetDestroyedTarget>();
            }
        }
    }

    panel_visibility.set_if_neq(if matches!(state, InsetPanelState::Hidden) {
        Visibility::Hidden
    } else {
        Visibility::Visible
    });
    let overlay_visibility = if matches!(state, InsetPanelState::NoSignal) {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    for mut visibility in &mut q_no_signal {
        visibility.set_if_neq(overlay_visibility);
    }

    let pose = match state {
        InsetPanelState::Live { target, anchor } => {
            let player_anchor = q_player
                .iter()
                .next()
                .map(|(transform, com, ..)| live_structure_anchor(transform, com))
                // No player anchor (teardown): fall back to a fixed bearing
                // so the pose stays finite rather than degenerate.
                .unwrap_or(anchor + Vec3::Z);
            let radius = zoomable_framing_radius(target, anchor, &q_children, &q_aabb);
            let pose = inset_camera_pose(anchor, player_anchor, radius);
            commands
                .entity(panel)
                .insert(TargetInsetLastFramed { target, pose });
            pose
        }
        InsetPanelState::KillCam { pose } => pose,
        InsetPanelState::NoSignal | InsetPanelState::Hidden => {
            // No second render: tear the camera down.
            for (camera, _) in &q_camera {
                commands.entity(camera).despawn();
            }
            return;
        }
    };

    if let Ok((_, mut transform)) = q_camera.single_mut() {
        *transform = pose;
    } else if let Some(image) = render_target.0.clone() {
        commands.spawn(inset_camera_bundle(image, pose));
    }
}

/// The frame carries the safety state (shape + color): hot = the lock
/// red border + the armed corner ticks; safe = quiet steel, no ticks. The
/// caption names the [`inset_subject`] target over its `DST` and `CLS` line,
/// the same readout the combat reticle carries. A combat target adds its
/// neutralized state or relation and takes the relation color; a travel
/// target stays in quiet steel.
#[expect(
    clippy::type_complexity,
    reason = "disjoint frame/tick queries need explicit Without filters"
)]
fn drive_inset_frame_state(
    q_player: Query<
        (
            Entity,
            Option<&Allegiance>,
            &WeaponsHot,
            &CombatLock,
            &TravelLock,
            &GlobalTransform,
            Option<&LinearVelocity>,
        ),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
    q_alive: Query<Entity>,
    q_target: Query<(
        Option<&Name>,
        Option<&Allegiance>,
        Option<&RetaliationTarget>,
        Has<NeutralizedMarker>,
        &GlobalTransform,
        Option<&LinearVelocity>,
    )>,
    q_kill_cam: Query<(), (With<TargetInsetHudMarker>, With<TargetInsetKillCam>)>,
    mut q_frame: Query<&mut BorderColor, With<TargetInsetHudMarker>>,
    mut q_ticks: Query<
        &mut Visibility,
        (
            With<TargetInsetArmedTickMarker>,
            Without<TargetInsetHudMarker>,
        ),
    >,
    mut q_caption: Query<(&mut Text, &mut TextColor), With<TargetInsetCaptionMarker>>,
) {
    let Some((player, player_allegiance, hot, combat, travel, ship_transform, ship_vel)) =
        q_player.iter().next()
    else {
        return;
    };

    let border = if hot.0 {
        INSET_BORDER_HOT_COLOR
    } else {
        INSET_BORDER_SAFE_COLOR
    };
    for mut frame in &mut q_frame {
        let next = BorderColor::all(border);
        if *frame != next {
            *frame = next;
        }
    }
    let tick_visibility = if hot.0 {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for mut visibility in &mut q_ticks {
        visibility.set_if_neq(tick_visibility);
    }

    // The kill cam films the destroyed combat target, so no other target's
    // caption may sit over it. The plugin's sync point after
    // `drive_inset_camera` makes a kill cam started this frame visible here.
    let subject = if q_kill_cam.is_empty() {
        inset_subject(combat, travel, &q_alive)
    } else {
        None
    };
    let details =
        subject.and_then(|(slot, target)| Some((slot, target, q_target.get(target).ok()?)));
    let (caption, caption_color) = match details {
        Some((
            slot,
            target,
            (name, allegiance, retaliation, neutralized, target_transform, target_vel),
        )) => {
            let name = name.map_or_else(|| "CONTACT".to_string(), |name| name.to_string());
            let ship_pos = ship_transform.translation();
            let target_pos = target_transform.translation();
            let closing = match (ship_vel, target_vel) {
                (Some(ship_vel), Some(target_vel)) => {
                    closing_speed(ship_pos, **ship_vel, target_pos, **target_vel)
                }
                _ => None,
            };
            let readout = format!(
                "{}  {}",
                distance_line(ship_pos.distance(target_pos)),
                closing_line(closing)
            );
            match slot {
                InsetSlotType::Combat => {
                    // The player's ship flies no civilization, so a
                    // civilization edge never decides a pair with it.
                    let viewer = RelationParty {
                        entity: player,
                        allegiance: player_allegiance,
                        retaliation: None,
                        civilization: None,
                    };
                    let contact = RelationParty {
                        entity: target,
                        allegiance,
                        retaliation,
                        civilization: None,
                    };
                    let (relation_tag, color) = match ship_relation(viewer, contact) {
                        Relation::Hostile => ("HOSTILE", FACTION_HOSTILE_COLOR),
                        Relation::Own => ("OWN", FACTION_OWN_COLOR),
                        Relation::Neutral => ("NEUTRAL", FACTION_NEUTRAL_COLOR),
                    };
                    let tag = if neutralized {
                        "NEUTRALIZED"
                    } else {
                        relation_tag
                    };
                    (format!("{name} - {tag}\n{readout}"), color)
                }
                InsetSlotType::Travel => (format!("{name}\n{readout}"), INSET_BORDER_SAFE_COLOR),
            }
        }
        None => (String::new(), FACTION_NEUTRAL_COLOR),
    };
    for (mut text, mut color) in &mut q_caption {
        if text.0 != caption {
            text.0 = caption.clone();
        }
        if color.0 != caption_color {
            color.0 = caption_color;
        }
    }
}

/// Confirm neutralization only for the player's held target. Other ships can
/// defeat each other outside the player's view; those transitions must not
/// produce player-facing credit. The persistent caption and hollow world marker
/// remain after this inset-local flash fades.
fn flash_locked_target_neutralized(
    time: Res<Time>,
    theme: Res<ActiveUiTheme>,
    q_player: Query<&CombatLock, With<PlayerSpaceshipMarker>>,
    q_newly_neutralized: Query<(), Added<NeutralizedMarker>>,
    mut q_flash: Query<
        (
            &mut TargetInsetNeutralizedFlashMarker,
            &mut Visibility,
            &mut TextColor,
            &mut BackgroundColor,
        ),
        (
            With<TargetInsetNeutralizedFlashMarker>,
            Without<TargetInsetDestroyedFlashMarker>,
        ),
    >,
) {
    let triggered = q_player
        .iter()
        .next()
        .and_then(|lock| lock.0)
        .is_some_and(|target| q_newly_neutralized.contains(target));

    for (mut flash, mut visibility, mut text, mut backdrop) in &mut q_flash {
        if triggered {
            flash.remaining = NEUTRALIZED_FLASH_SECS;
            visibility.set_if_neq(Visibility::Inherited);
        } else {
            flash.remaining = (flash.remaining - time.delta_secs()).max(0.0);
        }

        if flash.remaining <= 0.0 {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        }

        let alpha = (flash.remaining / CONFIRMATION_FADE_SECS).clamp(0.0, 1.0);
        text.0 = neutralized_flash_color(&theme).with_alpha(alpha);
        backdrop.0 =
            NEUTRALIZED_FLASH_BACKDROP.with_alpha(NEUTRALIZED_FLASH_BACKDROP.alpha() * alpha);
    }
}

/// Hold `DESTROYED` over a destruction-confirmed kill cam. The camera's own
/// countdown is the single lifetime source, so text and final shot close
/// together.
fn show_confirmed_destruction(
    theme: Res<ActiveUiTheme>,
    q_player: Query<&CombatLock, With<PlayerSpaceshipMarker>>,
    q_panel: Query<(&TargetInsetKillCam, &TargetInsetDestroyedTarget), With<TargetInsetHudMarker>>,
    mut q_flash: Query<
        (&mut Visibility, &mut TextColor, &mut BackgroundColor),
        (
            With<TargetInsetDestroyedFlashMarker>,
            Without<TargetInsetNeutralizedFlashMarker>,
        ),
    >,
    mut q_neutralized: Query<
        &mut Visibility,
        (
            With<TargetInsetNeutralizedFlashMarker>,
            Without<TargetInsetDestroyedFlashMarker>,
        ),
    >,
) {
    let remaining = q_panel.iter().next().and_then(|(kill_cam, destroyed)| {
        let replaced = q_player
            .iter()
            .next()
            .and_then(|lock| lock.0)
            .is_some_and(|target| target != destroyed.0);
        (!replaced).then_some(kill_cam.remaining)
    });
    for (mut visibility, mut text, mut backdrop) in &mut q_flash {
        let Some(remaining) = remaining.filter(|remaining| *remaining > 0.0) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        visibility.set_if_neq(Visibility::Inherited);
        let alpha = (remaining / CONFIRMATION_FADE_SECS).clamp(0.0, 1.0);
        text.0 = destroyed_flash_color(&theme).with_alpha(alpha);
        backdrop.0 = DESTROYED_FLASH_BACKDROP.with_alpha(DESTROYED_FLASH_BACKDROP.alpha() * alpha);
    }
    if remaining.is_some() {
        for mut visibility in &mut q_neutralized {
            visibility.set_if_neq(Visibility::Hidden);
        }
    }
}

/// Pulse the NO-SIGNAL hollow square so the overlay reads as "scanning, no
/// visual" rather than a stuck frame. Cheap alpha breathing on the saved
/// presentation clock, so a Load keeps its phase.
fn pulse_no_signal(
    clock: Res<PresentationClock>,
    mut q_pulse: Query<&mut BorderColor, With<TargetInsetNoSignalPulseMarker>>,
) {
    let phase = (clock.secs() * NO_SIGNAL_PULSE_HZ * std::f32::consts::TAU).sin();
    let alpha = 0.35 + 0.4 * (0.5 + 0.5 * phase);
    for mut border in &mut q_pulse {
        *border = BorderColor::all(INSET_BORDER_SAFE_COLOR.with_alpha(alpha));
    }
}

/// Keep exactly one highlight overlay on the fine-locked section, and
/// none otherwise. The selection is already focus-gated by the targeting layer
/// (`ComponentLock.section` is only `Some` while focused), so
/// this reconcile just mirrors it; a detached/despawned section drops its
/// overlay (a despawned section takes its child overlay with it, but a
/// re-selected sibling still needs the stale one cleared).
fn sync_section_highlight(
    mut commands: Commands,
    q_player: Query<&ComponentLock, With<PlayerSpaceshipMarker>>,
    assets: Option<Res<TargetInsetHighlightAssets>>,
    q_highlights: Query<(Entity, &TargetInsetHighlightOf), With<TargetInsetHighlightMarker>>,
    q_sections: Query<(), With<SectionMarker>>,
) {
    // Only highlight a section that still exists (attached or inactive-in-place
    // both keep the SectionMarker; despawn/detach removes it).
    let selected = q_player
        .iter()
        .next()
        .and_then(|component| component.section)
        .filter(|section| q_sections.get(*section).is_ok());

    // Drop overlays that no longer match the selection.
    for (overlay, of) in &q_highlights {
        if selected != Some(**of) {
            commands.entity(overlay).despawn();
        }
    }

    let Some(section) = selected else {
        return;
    };
    let Some(assets) = assets else {
        // Assets not built yet (no player HUD): nothing to spawn with.
        return;
    };
    let already = q_highlights.iter().any(|(_, of)| **of == section);
    if !already {
        commands
            .entity(section)
            .with_child(highlight_bundle(&assets, section));
    }
}

/// One shell child, scaled just past the section's unit box.
fn highlight_bundle(assets: &TargetInsetHighlightAssets, section: Entity) -> impl Bundle {
    (
        Name::new("TargetInsetHighlight"),
        TargetInsetHighlightMarker,
        TargetInsetHighlightOf(section),
        Mesh3d(assets.mesh.clone()),
        MeshMaterial3d(assets.material.clone()),
        NotShadowCaster,
        Transform::from_scale(Vec3::splat(HIGHLIGHT_SCALE)),
    )
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;

    use super::*;

    // -- caption --

    /// The caption sits on the inside of the bottom edge, so its box must stay
    /// clear of every armed corner tick, the bottom-left L first.
    #[test]
    fn the_inset_caption_clears_the_corner_brackets() {
        use crate::chip_layout_rig::{chip_layout_app, measure, settle};

        let mut app = chip_layout_app();
        app.world_mut()
            .spawn(target_inset_hud(Handle::<Image>::default()));
        let caption = app
            .world_mut()
            .query_filtered::<Entity, With<TargetInsetCaptionMarker>>()
            .single(app.world())
            .expect("one caption");
        app.world_mut().entity_mut(caption).insert(Text::new(
            "RAIDER 1 - NEUTRALIZED\nDST 12.50 km  CLS +100.0 m/s",
        ));
        settle(&mut app);

        let caption_rect = measure(&app, caption).rect;
        assert!(
            caption_rect.width() > 0.0,
            "delivery guard: the caption was laid out"
        );
        let ticks: Vec<Entity> = app
            .world_mut()
            .query_filtered::<Entity, With<TargetInsetArmedTickMarker>>()
            .iter(app.world())
            .collect();
        assert_eq!(ticks.len(), 8, "delivery guard: two ticks per corner");
        for tick in ticks {
            let tick_rect = measure(&app, tick).rect;
            assert!(
                tick_rect.intersect(caption_rect).is_empty(),
                "the caption {caption_rect:?} covers the tick {tick_rect:?}"
            );
        }
    }

    // -- placement --

    fn inset_top(world: &mut World) -> f32 {
        let node = world
            .query_filtered::<&Node, With<TargetInsetHudMarker>>()
            .single(world)
            .expect("one inset");
        match node.top {
            Val::Px(px) => px,
            other => panic!("the inset is placed in pixels, got {other:?}"),
        }
    }

    #[test]
    fn the_inset_clears_the_live_status_bar() {
        let mut world = World::new();
        world.init_resource::<Assets<Image>>();
        let image = world.resource_mut::<Assets<Image>>().reserve_handle();
        world.spawn(target_inset_hud(image));

        // No status bar: the panel keeps its own corner inset.
        world.run_system_once(clear_the_status_bar).unwrap();
        assert_eq!(inset_top(&mut world), INSET_TOP_MIN_PX);

        // One 24 px item row with its 4 px margins, at the bar's 10 px top.
        let bar = world
            .spawn((
                StatusBarRootMarker,
                Node {
                    top: Val::Px(10.0),
                    ..default()
                },
                ComputedNode {
                    size: Vec2::new(160.0, 32.0),
                    ..ComputedNode::DEFAULT
                },
            ))
            .id();
        world.run_system_once(clear_the_status_bar).unwrap();
        let one_row = inset_top(&mut world);
        assert_eq!(one_row, 46.0, "just under the row the panel used to guess");

        // A second row pushes the panel down with it.
        world.get_mut::<ComputedNode>(bar).unwrap().size.y = 64.0;
        world.run_system_once(clear_the_status_bar).unwrap();
        assert_eq!(inset_top(&mut world), one_row + 32.0);
    }

    // -- render target --

    /// The inset renders the whole scene a SECOND time. It used to do that at
    /// 512 into a 256 panel: four times the pixels, and the downscale threw
    /// three quarters of them away. Pin the texture to the panel so a later
    /// panel resize cannot silently re-open the gap.
    #[test]
    fn the_render_target_is_the_size_of_the_panel_it_fills() {
        let mut images = Assets::<Image>::default();
        let handle = create_render_target(&mut images);
        let image = images.get(&handle).expect("render target image exists");
        assert_eq!(image.texture_descriptor.size.width, INSET_PANEL_PX as u32);
        assert_eq!(image.texture_descriptor.size.height, INSET_PANEL_PX as u32);
    }

    // -- framing --

    /// The inset frames what the player SEES. A beacon-shaped body - a small
    /// solid orb inside a huge authored trigger sphere - must be framed off
    /// the orb: the shared walk skips sensors, so the pose cannot be pulled
    /// back to hold a trigger volume the player cannot see.
    #[test]
    fn a_trigger_volume_never_sets_the_inset_framing_radius() {
        let mut world = World::new();
        // 4 x 4 x 4 of visible orb, wrapped in 100 x 100 x 100 of trigger.
        let orb = world
            .spawn(ColliderAabb::from_min_max(
                Vec3::splat(-2.0),
                Vec3::splat(2.0),
            ))
            .id();
        let trigger = world
            .spawn((
                ColliderAabb::from_min_max(Vec3::splat(-50.0), Vec3::splat(50.0)),
                Sensor,
            ))
            .id();
        let body = world.spawn_empty().add_children(&[orb, trigger]).id();

        let radius = world
            .run_system_once(
                move |q_children: Query<&Children>,
                      q_aabb: Query<&ColliderAabb, Without<Sensor>>| {
                    zoomable_framing_radius(body, Vec3::ZERO, &q_children, &q_aabb)
                },
            )
            .expect("the system runs");

        // Anchored on the orb's own centre: half the orb box's diagonal.
        let orb_radius = (48.0_f32).sqrt() * 0.5;
        assert!(
            (radius - orb_radius).abs() < 1e-4,
            "framed on the orb's {orb_radius}, not the trigger's: {radius}"
        );
    }

    // -- camera lifecycle --

    /// Build the focused rig: panel + player + focused target with `n`
    /// sections. Returns (world, player, target).
    fn rig(n: usize) -> (World, Entity, Entity) {
        let mut world = World::new();
        world.insert_resource(Time::<()>::default());
        world.insert_resource(super::super::HudVisibility::On);
        world.insert_resource(TargetInsetRenderTarget(Some(Handle::default())));
        world.spawn((Name::new("panel"), TargetInsetHudMarker, Visibility::Hidden));
        world.spawn((
            Name::new("no-signal"),
            TargetInsetNoSignalMarker,
            Visibility::Hidden,
        ));
        let player = world
            .spawn((
                SpaceshipRootMarker,
                PlayerSpaceshipMarker,
                Transform::from_xyz(0.0, 0.0, 0.0),
            ))
            .id();
        let target = world
            .spawn((
                SpaceshipRootMarker,
                InsetZoomable,
                Transform::from_xyz(0.0, 0.0, -50.0),
            ))
            .id();
        for i in 0..n {
            world.spawn((
                SectionMarker,
                ChildOf(target),
                GlobalTransform::from_xyz(0.0, 0.0, -50.0 + i as f32),
            ));
        }
        world.entity_mut(player).insert((
            CombatLock(Some(target)),
            TravelLock(None),
            LockFocus {
                target: Some(target),
                seconds: f32::MAX,
            },
        ));
        (world, player, target)
    }

    fn camera_count(world: &mut World) -> usize {
        world
            .query_filtered::<(), With<TargetInsetCameraMarker>>()
            .iter(world)
            .count()
    }

    fn panel_visibility(world: &mut World) -> Visibility {
        *world
            .query_filtered::<&Visibility, With<TargetInsetHudMarker>>()
            .iter(world)
            .next()
            .expect("panel exists")
    }

    fn overlay_visibility(world: &mut World) -> Visibility {
        *world
            .query_filtered::<&Visibility, With<TargetInsetNoSignalMarker>>()
            .iter(world)
            .next()
            .expect("overlay exists")
    }

    #[test]
    fn camera_and_panel_appear_the_moment_the_lock_exists() {
        // Inset-on-lock: the
        // panel is up whenever a combat lock exists - the focus dwell no
        // longer gates it. The rig's dwell is stripped to zero to prove it
        // (under the old focus gate this rig showed nothing for 1.5 s).
        let (mut world, player, target) = rig(3);
        world.get_mut::<LockFocus>(player).unwrap().seconds = 0.0;

        world.run_system_once(drive_inset_camera).unwrap();
        assert_eq!(
            camera_count(&mut world),
            1,
            "locked (dwell irrelevant): one inset camera"
        );
        assert_eq!(
            panel_visibility(&mut world),
            Visibility::Visible,
            "locked: panel shown at lock time"
        );
        assert_eq!(
            overlay_visibility(&mut world),
            Visibility::Hidden,
            "a live camera framing needs no NO-SIGNAL overlay"
        );

        // Delivery guard: clearing the LOCK tears everything down (the
        // positive state above proves the assertion can differ).
        world.get_mut::<CombatLock>(player).unwrap().0 = None;
        world.run_system_once(drive_inset_camera).unwrap();
        assert_eq!(camera_count(&mut world), 0, "no lock: camera despawned");
        assert_eq!(
            panel_visibility(&mut world),
            Visibility::Hidden,
            "no lock: panel hidden"
        );

        let _ = target;
    }

    #[test]
    fn camera_does_not_duplicate_across_frames() {
        let (mut world, _player, _target) = rig(3);
        world.run_system_once(drive_inset_camera).unwrap();
        world.run_system_once(drive_inset_camera).unwrap();
        world.run_system_once(drive_inset_camera).unwrap();
        assert_eq!(
            camera_count(&mut world),
            1,
            "the reconcile keeps exactly one inset camera"
        );
    }

    #[test]
    fn a_fresh_lock_retargets_the_camera_a_sweep_never_blinks_the_panel() {
        let (mut world, player, _target) = rig(3);
        world.run_system_once(drive_inset_camera).unwrap();
        assert_eq!(camera_count(&mut world), 1);

        // Re-lock to another ZOOMABLE body (a live sweep retarget): the one
        // camera stays, the panel never blinks - the viewfinder.
        let other = world
            .spawn((SpaceshipRootMarker, InsetZoomable, Transform::default()))
            .id();
        world.get_mut::<CombatLock>(player).unwrap().0 = Some(other);
        world.run_system_once(drive_inset_camera).unwrap();
        assert_eq!(camera_count(&mut world), 1, "retarget keeps one camera");
        assert_eq!(panel_visibility(&mut world), Visibility::Visible);
    }

    #[test]
    fn camera_absent_while_hud_chrome_is_hidden() {
        let (mut world, _player, _target) = rig(3);

        // Focused, but the HUD is cleared (the cinematic level
        // drops everything): the inset panel is tier-hidden, so the second
        // render must not run either.
        world.insert_resource(super::super::HudVisibility::Cinematic);
        world.run_system_once(drive_inset_camera).unwrap();
        assert_eq!(
            camera_count(&mut world),
            0,
            "hidden chrome: no inset camera renders while the panel is hidden"
        );
        assert_eq!(panel_visibility(&mut world), Visibility::Hidden);

        // Delivery guard: showing chrome again brings the inset back, so the
        // assertion above is really gated on visibility.
        world.insert_resource(super::super::HudVisibility::On);
        world.run_system_once(drive_inset_camera).unwrap();
        assert_eq!(camera_count(&mut world), 1);
        assert_eq!(panel_visibility(&mut world), Visibility::Visible);
    }

    #[test]
    fn a_non_zoomable_combat_lock_holds_no_signal_over_a_framable_travel_target() {
        // A combat lock on a body that is NOT flagged InsetZoomable (a beacon)
        // gets no camera, but it owns the slot: the panel HOLDS with the
        // NO-SIGNAL overlay even though the travel target could be framed.
        let (mut world, player, target) = rig(3);
        world.entity_mut(target).remove::<InsetZoomable>();
        let station = world
            .spawn((InsetZoomable, Transform::from_xyz(0.0, 0.0, -80.0)))
            .id();
        world.get_mut::<TravelLock>(player).unwrap().0 = Some(station);

        world.run_system_once(drive_inset_camera).unwrap();
        assert_eq!(
            camera_count(&mut world),
            0,
            "a non-zoomable combat lock renders no second view"
        );
        assert_eq!(
            panel_visibility(&mut world),
            Visibility::Visible,
            "the panel holds through the beacon"
        );
        assert_eq!(
            overlay_visibility(&mut world),
            Visibility::Visible,
            "NO-SIGNAL covers the stale render"
        );

        // Delivery guard: clearing the combat lock frames the travel target,
        // so the assertions above are really gated on combat priority.
        world.get_mut::<CombatLock>(player).unwrap().0 = None;
        world.run_system_once(drive_inset_camera).unwrap();
        assert_eq!(camera_count(&mut world), 1);
        assert_eq!(panel_visibility(&mut world), Visibility::Visible);
        assert_eq!(overlay_visibility(&mut world), Visibility::Hidden);
    }

    fn panel_entity(world: &mut World) -> Entity {
        world
            .query_filtered::<Entity, With<TargetInsetHudMarker>>()
            .iter(world)
            .next()
            .expect("panel exists")
    }

    fn camera_pose(world: &mut World) -> Transform {
        *world
            .query_filtered::<&Transform, With<TargetInsetCameraMarker>>()
            .iter(world)
            .next()
            .expect("inset camera exists")
    }

    #[test]
    fn the_kill_cam_holds_the_final_shot_when_the_target_dies() {
        // The framed target DYING (it is
        // despawned) freezes the panel on its final pose for
        // KILL_CAM_SECS instead of slamming shut, then closes.
        let (mut world, player, target) = rig(3);
        world.run_system_once(drive_inset_camera).unwrap();
        let final_pose = camera_pose(&mut world);
        let panel = panel_entity(&mut world);

        // The destruction seam is recorded before despawn and lock validity
        // clears the missing target.
        world
            .entity_mut(panel)
            .insert(TargetInsetDestroyedTarget(target));
        world.despawn(target);
        world.get_mut::<CombatLock>(player).unwrap().0 = None;
        world.run_system_once(drive_inset_camera).unwrap();

        assert_eq!(
            panel_visibility(&mut world),
            Visibility::Visible,
            "the panel holds through the death"
        );
        assert_eq!(camera_count(&mut world), 1, "the camera keeps filming");
        assert_eq!(
            camera_pose(&mut world),
            final_pose,
            "the shot is FROZEN at the final pose"
        );
        assert_eq!(
            overlay_visibility(&mut world),
            Visibility::Hidden,
            "no NO-SIGNAL during the kill cam"
        );
        assert!(
            world.get::<TargetInsetKillCam>(panel).is_some(),
            "the kill cam is armed"
        );

        // A second frame mid-linger: still holding (the countdown needs
        // real time; the rig's clock has zero delta).
        world.run_system_once(drive_inset_camera).unwrap();
        assert_eq!(panel_visibility(&mut world), Visibility::Visible);

        // Expiry (forced, the ghost-test shape): everything closes.
        world
            .get_mut::<TargetInsetKillCam>(panel)
            .unwrap()
            .remaining = -1.0;
        world.run_system_once(drive_inset_camera).unwrap();
        assert_eq!(panel_visibility(&mut world), Visibility::Hidden);
        assert_eq!(camera_count(&mut world), 0, "expiry tears the camera down");
        // The state components clear (the removes are deferred one run).
        world.run_system_once(drive_inset_camera).unwrap();
        assert!(world.get::<TargetInsetKillCam>(panel).is_none());
        assert!(world.get::<TargetInsetLastFramed>(panel).is_none());
    }

    #[test]
    fn an_unconfirmed_despawn_does_not_start_a_kill_cam() {
        let (mut world, player, target) = rig(3);
        world.run_system_once(drive_inset_camera).unwrap();
        let panel = panel_entity(&mut world);

        world.despawn(target);
        world.get_mut::<CombatLock>(player).unwrap().0 = None;
        world.run_system_once(drive_inset_camera).unwrap();

        assert_eq!(panel_visibility(&mut world), Visibility::Hidden);
        assert_eq!(camera_count(&mut world), 0);
        assert!(
            world.get::<TargetInsetKillCam>(panel).is_none(),
            "cleanup and teardown are not physical destruction"
        );
    }

    #[test]
    fn a_cleared_but_alive_target_does_not_linger() {
        // The discriminator: tap-clear / decay / allegiance-flip leave the
        // target ALIVE - the panel closes as it always did (the death case
        // above is the delivery guard that the linger machinery works).
        let (mut world, player, target) = rig(3);
        world.run_system_once(drive_inset_camera).unwrap();
        let panel = panel_entity(&mut world);

        world.get_mut::<CombatLock>(player).unwrap().0 = None;
        world.run_system_once(drive_inset_camera).unwrap();

        assert_eq!(
            panel_visibility(&mut world),
            Visibility::Hidden,
            "a cleared-but-alive target closes immediately"
        );
        assert_eq!(camera_count(&mut world), 0);
        assert!(world.get::<TargetInsetKillCam>(panel).is_none());
        let _ = target;
    }

    #[test]
    fn a_fresh_lock_preempts_the_kill_cam() {
        let (mut world, player, target) = rig(3);
        world.run_system_once(drive_inset_camera).unwrap();
        let panel = panel_entity(&mut world);

        world
            .entity_mut(panel)
            .insert(TargetInsetDestroyedTarget(target));
        world.despawn(target);
        world.get_mut::<CombatLock>(player).unwrap().0 = None;
        world.run_system_once(drive_inset_camera).unwrap();
        assert!(
            world.get::<TargetInsetKillCam>(panel).is_some(),
            "delivery guard: the kill cam was running"
        );

        // The live viewfinder always wins: a fresh zoomable lock re-frames.
        let next = world
            .spawn((
                SpaceshipRootMarker,
                InsetZoomable,
                Transform::from_xyz(10.0, 0.0, -30.0),
            ))
            .id();
        world.get_mut::<CombatLock>(player).unwrap().0 = Some(next);
        world.run_system_once(drive_inset_camera).unwrap();

        assert_eq!(camera_count(&mut world), 1);
        assert_eq!(panel_visibility(&mut world), Visibility::Visible);
        // The removes/inserts are deferred: settle one run, then the state
        // reflects the new framing.
        world.run_system_once(drive_inset_camera).unwrap();
        assert!(world.get::<TargetInsetKillCam>(panel).is_none());
        assert_eq!(
            world
                .get::<TargetInsetLastFramed>(panel)
                .map(|last| last.target),
            Some(next),
            "the frame memory follows the new lock"
        );
    }

    #[test]
    fn hiding_the_chrome_ends_the_kill_cam_immediately() {
        let (mut world, player, target) = rig(3);
        world.run_system_once(drive_inset_camera).unwrap();
        let panel = panel_entity(&mut world);

        world
            .entity_mut(panel)
            .insert(TargetInsetDestroyedTarget(target));
        world.despawn(target);
        world.get_mut::<CombatLock>(player).unwrap().0 = None;
        world.run_system_once(drive_inset_camera).unwrap();
        assert!(
            world.get::<TargetInsetKillCam>(panel).is_some(),
            "delivery guard: the kill cam was running"
        );

        world.insert_resource(super::super::HudVisibility::Cinematic);
        world.run_system_once(drive_inset_camera).unwrap();
        assert_eq!(panel_visibility(&mut world), Visibility::Hidden);
        assert_eq!(camera_count(&mut world), 0, "chrome-hide is immediate");
    }

    #[test]
    fn the_destruction_seam_confirms_only_the_framed_lock() {
        let mut app = App::new();
        app.add_observer(confirm_locked_target_destroyed);
        let target = app.world_mut().spawn_empty().id();
        let other = app.world_mut().spawn_empty().id();
        app.world_mut()
            .spawn((PlayerSpaceshipMarker, CombatLock(Some(target))));
        let panel = app
            .world_mut()
            .spawn((
                TargetInsetHudMarker,
                TargetInsetLastFramed {
                    target,
                    pose: Transform::IDENTITY,
                },
            ))
            .id();

        app.world_mut()
            .entity_mut(other)
            .insert(IntegrityDestroyMarker);
        assert!(
            app.world()
                .get::<TargetInsetDestroyedTarget>(panel)
                .is_none(),
            "an unrelated destruction does not claim player credit"
        );

        app.world_mut()
            .entity_mut(target)
            .insert(IntegrityDestroyMarker);
        assert_eq!(
            app.world()
                .get::<TargetInsetDestroyedTarget>(panel)
                .map(|confirmed| confirmed.0),
            Some(target)
        );
    }

    #[test]
    fn confirmed_destruction_owns_the_kill_cam_ribbon() {
        let mut world = World::new();
        // The paint system reads the live theme; `NovaUiPlugin` owns it in
        // production and a bare `World` has none.
        world.init_resource::<ActiveUiTheme>();
        let target = world.spawn_empty().id();
        let player = world.spawn((PlayerSpaceshipMarker, CombatLock(None))).id();
        world.spawn((
            TargetInsetHudMarker,
            TargetInsetKillCam {
                pose: Transform::IDENTITY,
                remaining: KILL_CAM_SECS,
            },
            TargetInsetDestroyedTarget(target),
        ));
        let flash = world
            .spawn((
                TargetInsetDestroyedFlashMarker,
                Visibility::Hidden,
                TextColor(Color::NONE),
                BackgroundColor(Color::NONE),
            ))
            .id();
        let neutralized = world
            .spawn((
                TargetInsetNeutralizedFlashMarker { remaining: 1.0 },
                Visibility::Inherited,
            ))
            .id();

        world.run_system_once(show_confirmed_destruction).unwrap();
        assert_eq!(
            *world.entity(flash).get::<Visibility>().unwrap(),
            Visibility::Inherited
        );
        assert_eq!(
            world.entity(flash).get::<TextColor>().unwrap().0,
            destroyed_flash_color(&ActiveUiTheme::default())
        );
        assert_eq!(
            *world.entity(neutralized).get::<Visibility>().unwrap(),
            Visibility::Hidden,
            "physical destruction supersedes a recent neutralization flash"
        );

        let next = world.spawn_empty().id();
        world.get_mut::<CombatLock>(player).unwrap().0 = Some(next);
        world.run_system_once(show_confirmed_destruction).unwrap();
        assert_eq!(
            *world.entity(flash).get::<Visibility>().unwrap(),
            Visibility::Hidden,
            "a fresh lock preempts the old target's ribbon"
        );
    }

    #[test]
    fn the_frame_carries_safety_and_target_details() {
        // Shape + color for safety, plus target details whenever a lock exists.
        let mut world = World::new();
        let target = world
            .spawn((
                Name::new("SCAVENGER"),
                Allegiance::Enemy,
                GlobalTransform::from_translation(Vec3::new(0.0, 0.0, -100.0)),
            ))
            .id();
        let player = world
            .spawn((
                SpaceshipRootMarker,
                PlayerSpaceshipMarker,
                GlobalTransform::IDENTITY,
                WeaponsHot(false),
                CombatLock(Some(target)),
                TravelLock(None),
            ))
            .id();
        let frame = world
            .spawn((
                TargetInsetHudMarker,
                BorderColor::all(INSET_BORDER_SAFE_COLOR),
            ))
            .id();
        let tick = world
            .spawn((TargetInsetArmedTickMarker, Visibility::Hidden))
            .id();
        let caption = world
            .spawn((
                TargetInsetCaptionMarker,
                Text::new(""),
                TextColor(FACTION_NEUTRAL_COLOR),
            ))
            .id();

        // Safe, locked on an enemy: neutral frame, no ticks, details visible.
        world.run_system_once(drive_inset_frame_state).unwrap();
        assert_eq!(
            *world.entity(frame).get::<BorderColor>().unwrap(),
            BorderColor::all(INSET_BORDER_SAFE_COLOR)
        );
        assert_eq!(
            *world.entity(tick).get::<Visibility>().unwrap(),
            Visibility::Hidden
        );
        assert_eq!(
            world.entity(caption).get::<Text>().unwrap().0,
            "SCAVENGER - HOSTILE\nDST 1.00 km  CLS   ---",
            "target details show at lock time"
        );
        assert_eq!(
            world.entity(caption).get::<TextColor>().unwrap().0,
            FACTION_HOSTILE_COLOR,
            "colored by relation"
        );

        // Neutralization replaces the relation tag but preserves the enemy
        // relation color and the held lock.
        world.entity_mut(target).insert(NeutralizedMarker);
        world.run_system_once(drive_inset_frame_state).unwrap();
        assert_eq!(
            world.entity(caption).get::<Text>().unwrap().0,
            "SCAVENGER - NEUTRALIZED\nDST 1.00 km  CLS   ---"
        );
        assert_eq!(
            world.entity(caption).get::<TextColor>().unwrap().0,
            FACTION_HOSTILE_COLOR,
            "neutralization is combat state, not allegiance"
        );
        assert_eq!(
            world.entity(player).get::<CombatLock>().unwrap().0,
            Some(target),
            "the wreck remains locked"
        );

        // Hot: red frame, ticks on.
        world.entity_mut(player).insert(WeaponsHot(true));
        world.run_system_once(drive_inset_frame_state).unwrap();
        assert_eq!(
            *world.entity(frame).get::<BorderColor>().unwrap(),
            BorderColor::all(INSET_BORDER_HOT_COLOR),
            "hot: the frame goes lock-red (color half)"
        );
        assert_eq!(
            *world.entity(tick).get::<Visibility>().unwrap(),
            Visibility::Inherited,
            "hot: the armed ticks appear (shape half)"
        );

        // A neutral lock reads NEUTRAL (delivery guard for the relation
        // branch), and no lock clears the line.
        let rock = world
            .spawn(GlobalTransform::from_translation(Vec3::new(
                0.0, 0.0, -50.0,
            )))
            .id();
        world.get_mut::<CombatLock>(player).unwrap().0 = Some(rock);
        world.run_system_once(drive_inset_frame_state).unwrap();
        assert_eq!(
            world.entity(caption).get::<Text>().unwrap().0,
            "CONTACT - NEUTRAL\nDST 500 m  CLS   ---",
            "an unnamed neutral body still gets a line"
        );
        world.get_mut::<CombatLock>(player).unwrap().0 = None;
        world.run_system_once(drive_inset_frame_state).unwrap();
        assert_eq!(world.entity(caption).get::<Text>().unwrap().0, "");
    }

    #[test]
    fn only_the_locked_targets_neutralization_flashes_in_the_inset() {
        let mut world = World::new();
        world.init_resource::<Time>();
        // The paint system reads the live theme; `NovaUiPlugin` owns it in
        // production and a bare `World` has none.
        world.init_resource::<ActiveUiTheme>();
        let target = world.spawn_empty().id();
        world.spawn(NeutralizedMarker);
        world.spawn((PlayerSpaceshipMarker, CombatLock(Some(target))));
        let flash = world
            .spawn((
                TargetInsetNeutralizedFlashMarker { remaining: 0.0 },
                Visibility::Hidden,
                TextColor(Color::NONE),
                BackgroundColor(Color::NONE),
            ))
            .id();
        let system = world.register_system(flash_locked_target_neutralized);

        world.run_system(system).unwrap();
        assert_eq!(
            *world.entity(flash).get::<Visibility>().unwrap(),
            Visibility::Hidden,
            "an unrelated ship's neutralization does not claim player credit"
        );

        world.entity_mut(target).insert(NeutralizedMarker);
        world.run_system(system).unwrap();
        assert_eq!(
            *world.entity(flash).get::<Visibility>().unwrap(),
            Visibility::Inherited
        );
        assert_eq!(
            world
                .entity(flash)
                .get::<TargetInsetNeutralizedFlashMarker>()
                .unwrap()
                .remaining,
            NEUTRALIZED_FLASH_SECS
        );
        assert_eq!(
            world.entity(flash).get::<TextColor>().unwrap().0,
            neutralized_flash_color(&ActiveUiTheme::default())
        );

        world
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(
                NEUTRALIZED_FLASH_SECS + 0.1,
            ));
        world.run_system(system).unwrap();
        assert_eq!(
            *world.entity(flash).get::<Visibility>().unwrap(),
            Visibility::Hidden,
            "the confirmation expires"
        );
    }

    /// The production inset systems in their plugin order, with a player
    /// holding no lock and a full panel. Returns (app, player).
    fn inset_app() -> (App, Entity) {
        let mut app = App::new();
        app.add_plugins(TargetInsetHudPlugin);
        app.init_resource::<Time>();
        app.init_resource::<ActiveUiTheme>();
        app.insert_resource(super::super::HudVisibility::On);
        app.insert_resource(TargetInsetRenderTarget(Some(Handle::default())));
        app.world_mut().spawn(target_inset_hud(Handle::default()));
        let player = app
            .world_mut()
            .spawn((
                SpaceshipRootMarker,
                PlayerSpaceshipMarker,
                Transform::IDENTITY,
                GlobalTransform::IDENTITY,
                LinearVelocity::ZERO,
                WeaponsHot(false),
                CombatLock(None),
                TravelLock(None),
            ))
            .id();
        (app, player)
    }

    /// A zoomable named body `z` engine units ahead of the player.
    fn spawn_body(app: &mut App, name: &str, z: f32) -> Entity {
        let at = Vec3::new(0.0, 0.0, -z);
        app.world_mut()
            .spawn((
                Name::new(name.to_string()),
                InsetZoomable,
                Transform::from_translation(at),
                GlobalTransform::from_translation(at),
            ))
            .id()
    }

    fn caption(world: &mut World) -> (String, Color) {
        let (text, color) = world
            .query_filtered::<(&Text, &TextColor), With<TargetInsetCaptionMarker>>()
            .single(world)
            .expect("one caption");
        (text.0.clone(), color.0)
    }

    fn framed_target(world: &mut World) -> Option<Entity> {
        world
            .query_filtered::<&TargetInsetLastFramed, With<TargetInsetHudMarker>>()
            .iter(world)
            .next()
            .map(|last| last.target)
    }

    #[test]
    fn the_combat_lock_owns_the_inset_and_the_travel_lock_takes_it_back() {
        let (mut app, player) = inset_app();
        let raider = spawn_body(&mut app, "RAIDER", 50.0);
        app.world_mut().entity_mut(raider).insert(Allegiance::Enemy);
        let depot = spawn_body(&mut app, "DEPOT", 80.0);
        // Drifting toward the player at one engine unit a second: 10 m/s.
        app.world_mut()
            .entity_mut(depot)
            .insert(LinearVelocity(Vec3::Z));
        app.world_mut()
            .entity_mut(player)
            .insert((CombatLock(Some(raider)), TravelLock(Some(depot))));

        app.update();
        assert_eq!(framed_target(app.world_mut()), Some(raider));
        assert_eq!(
            caption(app.world_mut()),
            (
                "RAIDER - HOSTILE\nDST 500 m  CLS   ---".to_string(),
                FACTION_HOSTILE_COLOR
            ),
            "the combat lock owns the slot over a framable travel target"
        );

        // Clearing the combat lock falls back to the travel target.
        app.world_mut().get_mut::<CombatLock>(player).unwrap().0 = None;
        app.update();
        assert_eq!(framed_target(app.world_mut()), Some(depot));
        assert_eq!(
            caption(app.world_mut()),
            (
                "DEPOT\nDST 800 m  CLS +10.0 m/s".to_string(),
                INSET_BORDER_SAFE_COLOR
            ),
            "travel shows quiet details with a signed closing speed"
        );

        // A combat target that vanishes without destruction proof is stale:
        // the travel target shows, no kill cam runs, and no lock moves.
        app.world_mut().get_mut::<CombatLock>(player).unwrap().0 = Some(raider);
        app.update();
        assert_eq!(framed_target(app.world_mut()), Some(raider));
        app.world_mut().despawn(raider);
        app.update();
        assert_eq!(framed_target(app.world_mut()), Some(depot));
        assert!(caption(app.world_mut()).0.starts_with("DEPOT\n"));
        assert!(app
            .world_mut()
            .query::<&TargetInsetKillCam>()
            .iter(app.world())
            .next()
            .is_none());
        assert_eq!(
            app.world().get::<CombatLock>(player).unwrap().0,
            Some(raider),
            "the inset writes no lock"
        );
        assert_eq!(
            app.world().get::<TravelLock>(player).unwrap().0,
            Some(depot)
        );
    }

    #[test]
    fn a_destroyed_combat_target_holds_the_kill_cam_before_the_travel_target() {
        let (mut app, player) = inset_app();
        let raider = spawn_body(&mut app, "RAIDER", 50.0);
        let depot = spawn_body(&mut app, "DEPOT", 80.0);
        app.world_mut()
            .entity_mut(player)
            .insert((CombatLock(Some(raider)), TravelLock(Some(depot))));
        app.update();
        let final_pose = camera_pose(app.world_mut());

        // The destruction seam while the lock holds, then the despawn and the
        // lock clear, all before one frame.
        app.world_mut()
            .entity_mut(raider)
            .insert(IntegrityDestroyMarker);
        app.world_mut().despawn(raider);
        app.world_mut().get_mut::<CombatLock>(player).unwrap().0 = None;
        app.update();

        // The same frame: the frozen final shot, no travel caption over it,
        // and the DESTROYED ribbon up.
        let panel = panel_entity(app.world_mut());
        assert!(app.world().get::<TargetInsetKillCam>(panel).is_some());
        assert_eq!(camera_pose(app.world_mut()), final_pose);
        assert_eq!(
            caption(app.world_mut()).0,
            "",
            "no travel caption over the kill-cam image"
        );
        let ribbon = *app
            .world_mut()
            .query_filtered::<&Visibility, With<TargetInsetDestroyedFlashMarker>>()
            .single(app.world())
            .unwrap();
        assert_eq!(ribbon, Visibility::Inherited);

        // The linger ends: the travel target takes the slot that frame.
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(KILL_CAM_SECS + 0.1));
        app.update();
        assert!(app.world().get::<TargetInsetKillCam>(panel).is_none());
        assert_eq!(framed_target(app.world_mut()), Some(depot));
        assert!(caption(app.world_mut()).0.starts_with("DEPOT\n"));
        assert_eq!(camera_count(app.world_mut()), 1);
        assert_eq!(
            app.world().get::<TravelLock>(player).unwrap().0,
            Some(depot),
            "the inset writes no lock"
        );
    }

    #[test]
    fn framing_radius_is_finite_for_a_section_less_body() {
        // A zoomable body with no collider AABB (a test torpedo/asteroid stand-in)
        // still yields a finite framing radius via the fallback, so the pose is
        // never NaN/degenerate.
        let mut world = World::new();
        let target = world.spawn_empty().id();
        let radius = world
            .run_system_once(
                move |q_children: Query<&Children>,
                      q_aabb: Query<&ColliderAabb, Without<Sensor>>| {
                    zoomable_framing_radius(target, Vec3::ZERO, &q_children, &q_aabb)
                },
            )
            .unwrap();
        assert!(radius.is_finite() && radius > 0.0);
    }

    // -- highlight --

    /// Build a world for the highlight reconcile: highlight assets (default
    /// handles, no real assets needed) + a focused target with `n` sections.
    fn highlight_rig(n: usize) -> (World, Entity, Vec<Entity>) {
        let mut world = World::new();
        world.insert_resource(TargetInsetHighlightAssets {
            mesh: Handle::default(),
            material: Handle::default(),
        });
        let target = world.spawn(SpaceshipRootMarker).id();
        let sections: Vec<Entity> = (0..n)
            .map(|_| world.spawn((SectionMarker, ChildOf(target))).id())
            .collect();
        let player = world
            .spawn((
                SpaceshipRootMarker,
                PlayerSpaceshipMarker,
                ComponentLock::default(),
            ))
            .id();
        (world, player, sections)
    }

    fn highlight_targets(world: &mut World) -> Vec<Entity> {
        let mut v: Vec<Entity> = world
            .query_filtered::<&TargetInsetHighlightOf, With<TargetInsetHighlightMarker>>()
            .iter(world)
            .map(|of| **of)
            .collect();
        v.sort();
        v
    }

    #[test]
    fn the_highlight_shell_never_casts_a_shadow() {
        // Crate convention: an instrument is a projection. This one is the
        // worst-placed of them - it wraps a real ship section, so a cast
        // shadow lands on the hull it is meant to be marking.
        let (mut world, player, sections) = highlight_rig(1);
        world.get_mut::<ComponentLock>(player).unwrap().section = Some(sections[0]);
        world.run_system_once(sync_section_highlight).unwrap();

        let highlight = world
            .query_filtered::<Entity, With<TargetInsetHighlightMarker>>()
            .single(&world)
            .expect("selecting a section spawns its shell");
        assert!(
            world.entity(highlight).contains::<NotShadowCaster>(),
            "the highlight shell must not cast a shadow onto its own section"
        );
    }

    #[test]
    fn highlight_follows_the_component_lock_and_reverts() {
        let (mut world, player, sections) = highlight_rig(3);
        let (a, b) = (sections[0], sections[1]);

        // Nothing selected: no overlay.
        world.run_system_once(sync_section_highlight).unwrap();
        assert!(highlight_targets(&mut world).is_empty());

        // Select a: exactly one overlay, on a.
        world.get_mut::<ComponentLock>(player).unwrap().section = Some(a);
        world.run_system_once(sync_section_highlight).unwrap();
        assert_eq!(highlight_targets(&mut world), vec![a]);

        // Move to b: the a overlay is dropped, one overlay on b.
        world.get_mut::<ComponentLock>(player).unwrap().section = Some(b);
        world.run_system_once(sync_section_highlight).unwrap();
        assert_eq!(highlight_targets(&mut world), vec![b]);
    }

    #[test]
    fn highlight_does_not_duplicate_across_frames() {
        let (mut world, player, sections) = highlight_rig(2);
        world.get_mut::<ComponentLock>(player).unwrap().section = Some(sections[0]);
        world.run_system_once(sync_section_highlight).unwrap();
        world.run_system_once(sync_section_highlight).unwrap();
        assert_eq!(highlight_targets(&mut world), vec![sections[0]]);
    }

    #[test]
    fn highlight_clears_when_its_section_dies() {
        let (mut world, player, sections) = highlight_rig(2);
        let a = sections[0];
        world.get_mut::<ComponentLock>(player).unwrap().section = Some(a);
        world.run_system_once(sync_section_highlight).unwrap();
        assert_eq!(highlight_targets(&mut world), vec![a]);

        // The section despawns (destroyed): its overlay child goes with it, and
        // the selection no longer resolves, so the reconcile settles to empty.
        world.despawn(a);
        world.run_system_once(sync_section_highlight).unwrap();
        assert!(highlight_targets(&mut world).is_empty());
    }
}
