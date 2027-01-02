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
//! Two lock lines sit at its bottom left and are the HUD's one copy of the
//! lock facts: the name and a short status (a combat lock adds the hull
//! bar), then the range, the closing speed and TTI for a combat lock or ETA
//! for a travel lock the GOTO flies to. [`lock_lines`] builds them.
//! During a radar sweep the panel is the VIEWFINDER. The focus dwell gates
//! only the component fine-lock. A lock on a non-zoomable body (beacon) holds
//! the panel with the NO-SIGNAL overlay instead of blinking, and a combat
//! beacon keeps the slot from a framable travel target. The frame color +
//! armed corner ticks carry the weapons-safety state. The camera is posed
//! each frame on the shown target's [`live_structure_anchor`] from a
//! scope-like player-relative bearing.

use avian3d::prelude::{ColliderAabb, ComputedCenterOfMass, LinearVelocity, Sensor};
use bevy::{
    camera::RenderTarget,
    ecs::{query::QueryData, system::SystemParam},
    light::NotShadowCaster,
    prelude::*,
    ui::ComputedUiRenderTargetInfo,
};
use nova_events::{
    prelude::{Meters, MetersPerSecond},
    EntityTypeName, ASTEROID_TYPE_NAME, PLANET_TYPE_NAME,
};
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
};

/// The `target_inset_hud` spawner, the inset camera, lock-line, highlight and kill-cam components,
/// and `TargetInsetHudPlugin`.
pub mod prelude {
    pub use super::{
        lock_lines, sight_closing_speed, target_inset_hud, InsetSlotType, InsetZoomable, LockLines,
        LockStatusType, LockTimerType, PlayerLockLines, TargetInsetArmedTickMarker,
        TargetInsetCameraMarker, TargetInsetDestroyedFlashMarker, TargetInsetHighlightAssets,
        TargetInsetHighlightMarker, TargetInsetHudMarker, TargetInsetHudPlugin, TargetInsetKillCam,
        TargetInsetLastFramed, TargetInsetLockLines, TargetInsetLockPartType,
        TargetInsetNeutralizedFlashMarker, TargetInsetNoSignalMarker, TargetInsetRenderTarget,
        CLOSING_ZERO_MPS,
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

/// Clear space (px) between the panel and the middle of the view. The player's
/// ship, the locked marker and its chip stand there, and in a small window the
/// whole panel would cover them. A view 720 px high has room for all of it.
const INSET_CENTRE_GAP_PX: f32 = 56.0;

/// The least height (px) the panel keeps in a small view or over the dialogue
/// box: the two lock lines and a strip of the picture.
pub(crate) const INSET_MIN_HEIGHT_PX: f32 = 64.0;

/// Height (px) of one row of HUD chip text: the font at Bevy's default line
/// height.
const INSET_ROW_PX: f32 = nova_ui::hud::CHIP_FONT * 1.2;

/// Height (px) that the lock lines take at the foot of the panel: two rows, the
/// gap between them, the slab's padding and its inset.
const INSET_LINES_PX: f32 = INSET_ROW_PX * 2.0 + metrics::GAP_S * 3.5;

/// Height (px) of the `DESTROYED` and `WRECK` ribbons: one row and its padding.
const INSET_RIBBON_PX: f32 = INSET_ROW_PX + metrics::GAP_S * 2.0;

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

/// The lock lines' inset from each side edge: past a bottom tick's arm (its
/// offset plus its length) and a 2 px gap, so the lines never cover an armed
/// corner.
const INSET_LINES_SIDE_PX: f32 = INSET_TICK_OFFSET_PX + INSET_TICK_LEN_PX + 2.0;

/// The lock lines slab's alpha. Denser than a HUD chip's: a chip sits over
/// space, the lines over the lit hull in the viewfinder image, where the
/// chip fill left red text on pale plating.
const INSET_LINES_FILL_ALPHA: f32 = 0.85;

/// The combat hull bar's size (px): a thin underline at the end of line 1.
const HULL_BAR_SIZE: Vec2 = Vec2::new(96.0, 3.0);

/// The closing speed (m/s) under which the line prints `+0.0`: half the
/// shared policy's last printed digit. The Map reads `Closing +0.0` under
/// it.
pub const CLOSING_ZERO_MPS: f32 = 0.05;

/// The least the hull bar shrinks to (px) when a long name and status need
/// the room: still a readable share.
const HULL_BAR_MIN_PX: f32 = 24.0;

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
/// holds steady instead of blinking during a sweep across it. The opaque
/// cover hides the last frame still in the inset's render texture.
const NO_SIGNAL_COVER_COLOR: Color = Color::srgb(0.02, 0.02, 0.035);
const NO_SIGNAL_PULSE_HZ: f32 = 1.6;
const NO_SIGNAL_BOX_PX: f32 = 48.0;
/// The most of the room above the lock lines that the NO-SIGNAL square takes.
const NO_SIGNAL_BOX_SHARE: f32 = 0.6;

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

/// One part of the lock lines. The slab carries [`TargetInsetLockLines`];
/// `paint_lock_lines` writes every other part from it.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Reflect)]
pub enum TargetInsetLockPartType {
    /// The slab that holds both lines; hidden while no lock shows.
    Slab,
    /// Line 1: the target's name.
    Name,
    /// Line 1: the short status word in its tone.
    Status,
    /// Line 1: the hull bar's track.
    HullTrack,
    /// Line 1: the hull bar's fill.
    HullFill,
    /// Line 2: the range.
    Range,
    /// Line 2: the signed closing speed.
    Closing,
    /// Line 2: `TTI` or `ETA`.
    TimerLabel,
    /// Line 2: the timer's seconds.
    TimerValue,
}

/// What the lock lines say this frame, on the slab. `None` while no lock
/// shows or while the kill cam films the destroyed target.
#[derive(Component, Debug, Clone, Default, PartialEq, Reflect)]
pub struct TargetInsetLockLines(pub Option<LockLines>);

/// The lock lines for the target the inset shows.
#[derive(Debug, Clone, PartialEq, Reflect)]
pub struct LockLines {
    /// The lock slot the view shows.
    pub slot: InsetSlotType,
    /// Line 1: the target's name.
    pub name: String,
    /// Line 1: the short status after the name. `None` for a body that has
    /// no status word (a torpedo on a travel lock).
    pub status: Option<LockStatusType>,
    /// Line 1: the combat target's hull share in `[0, 1]`. `None` for a
    /// travel lock and for a body with no hit points (a rock).
    pub hull: Option<f32>,
    /// Line 2: the range, such as `1.50 km`.
    pub range: String,
    /// Line 2: the signed closing speed, `+` while closing, such as
    /// `+42.0 m/s`. `None` while either body has no velocity.
    pub closing: Option<String>,
    /// Line 2: TTI for a combat lock with a torpedo estimate, ETA for a
    /// travel lock the GOTO flies to.
    pub timer: Option<LockTimerType>,
}

impl LockLines {
    /// Whether the lines take the threat look: a combat lock on a hostile,
    /// alive or a wreck.
    pub fn threat(&self) -> bool {
        self.slot == InsetSlotType::Combat
            && matches!(
                self.status,
                Some(
                    LockStatusType::Hostility(HostilityType::Hostile)
                        | LockStatusType::Wreck(Some(HostilityType::Hostile))
                )
            )
    }
}

/// The short status on line 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Reflect)]
pub enum LockStatusType {
    /// A live ship, by its hostility to you.
    Hostility(HostilityType),
    /// A ship or a station you own.
    Owned,
    /// A living station you do not own.
    Station,
    /// A nav beacon.
    Beacon,
    /// A dead hull: a neutralized or derelict ship or station. A combat lock
    /// keeps the hull's hostility for its tone: death is combat state, not a
    /// side.
    Wreck(Option<HostilityType>),
    /// An asteroid.
    Rock,
    /// A planet.
    Planet,
}

impl LockStatusType {
    /// The word line 1 shows.
    pub fn word(self) -> &'static str {
        match self {
            Self::Hostility(HostilityType::Hostile) => "ENEMY",
            Self::Hostility(HostilityType::Neutral) => "NEUTRAL",
            Self::Hostility(HostilityType::Own) => "OWN",
            Self::Owned => "OWNED",
            Self::Station => "STATION",
            Self::Beacon => "BEACON",
            Self::Wreck(_) => "WRECK",
            Self::Rock => "ROCK",
            Self::Planet => "PLANET",
        }
    }

    /// The theme colour the word takes.
    pub fn tone(self) -> UiColorType {
        match self {
            Self::Hostility(hostility) | Self::Wreck(Some(hostility)) => match hostility {
                HostilityType::Hostile => UiColorType::Danger,
                HostilityType::Own => UiColorType::Nominal,
                HostilityType::Neutral => UiColorType::TextSecondary,
            },
            Self::Owned => UiColorType::Nav,
            Self::Station | Self::Beacon | Self::Wreck(None) | Self::Rock | Self::Planet => {
                UiColorType::TextSecondary
            }
        }
    }
}

/// The timer on line 2.
#[derive(Debug, Clone, Copy, PartialEq, Reflect)]
pub enum LockTimerType {
    /// Seconds until your soonest torpedo reaches the combat target
    /// ([`PlayerTorpedoEta`]).
    Tti(f32),
    /// Seconds until the GOTO arrives at the travel target
    /// ([`ManeuverTelemetry::eta`]).
    Eta(f32),
}

impl LockTimerType {
    /// The label before the seconds.
    pub fn label(self) -> &'static str {
        match self {
            Self::Tti(_) => "TTI",
            Self::Eta(_) => "ETA",
        }
    }

    /// The seconds with their unit: TTI to a tenth, ETA whole.
    pub fn value(self) -> String {
        match self {
            Self::Tti(seconds) => format!("{seconds:.1} s"),
            Self::Eta(seconds) => format!("{seconds:.0} s"),
        }
    }
}

/// Brief `WRECK` confirmation shown over the inset when its locked target is
/// neutralized.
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
/// ticks (two per corner, an L each) and the lock lines.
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
                    align_items: AlignItems::FlexStart,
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
                        margin: UiRect::top(Val::Px(no_signal_box_px(INSET_PANEL_PX).0)),
                        border: UiRect::all(Val::Px(2.0)),
                        ..default()
                    },
                    BorderColor::all(INSET_BORDER_SAFE_COLOR),
                )],
            ),
            lock_lines_slab(),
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
                    top: Val::Px(ribbon_top_px(INSET_PANEL_PX)),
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
                Text::new("WRECK"),
                TextFont::from_font_size(nova_ui::hud::CHIP_FONT),
                UiText,
                TextColor(Color::NONE),
                TextLayout::justify(Justify::Center),
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(0.0),
                    top: Val::Px(ribbon_top_px(INSET_PANEL_PX)),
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

/// One text part of the lock lines, at `font` px, unwrapped: the slab clips a
/// long name rather than folding it into a third row.
fn lock_text(part: TargetInsetLockPartType, font: f32) -> impl Bundle {
    (
        Name::new(format!("InsetLock{part:?}")),
        part,
        Text::new(""),
        TextFont::from_font_size(font),
        UiText,
        TextLayout {
            linebreak: LineBreak::NoWrap,
            ..default()
        },
        TextColor(Color::NONE),
        Node::default(),
        Pickable::IGNORE,
    )
}

/// The lock lines: a slab across the bottom of the panel, between the bottom
/// corner ticks, on the family's chip fill so the words stay legible over a
/// lit hull. Line 1 holds the name, the status and the hull bar; line 2 the
/// range, the closing speed and the timer. Hidden until a lock shows.
fn lock_lines_slab() -> impl Bundle {
    let font = nova_ui::hud::CHIP_FONT;
    (
        Name::new("InsetLockLines"),
        TargetInsetLockPartType::Slab,
        TargetInsetLockLines::default(),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(INSET_LINES_SIDE_PX),
            right: Val::Px(INSET_LINES_SIDE_PX),
            bottom: Val::Px(metrics::GAP_S),
            display: Display::None,
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(metrics::GAP_S / 2.0),
            // A chip's padding, so the slab reads as one of the family.
            padding: UiRect::axes(Val::Px(metrics::PAD_X), Val::Px(metrics::GAP_S)),
            overflow: Overflow::clip(),
            ..default()
        },
        ThemedRadius::control(),
        BackgroundColor(nova_ui::hud::CHIP_FILL.with_alpha(INSET_LINES_FILL_ALPHA)),
        Pickable::IGNORE,
        children![
            (
                Name::new("InsetLockLine1"),
                Node {
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(metrics::GAP_L),
                    ..default()
                },
                Pickable::IGNORE,
                children![
                    lock_text(TargetInsetLockPartType::Name, font),
                    lock_text(TargetInsetLockPartType::Status, font),
                    (
                        Name::new("InsetLockHullTrack"),
                        TargetInsetLockPartType::HullTrack,
                        Node {
                            width: Val::Px(HULL_BAR_SIZE.x),
                            min_width: Val::Px(HULL_BAR_MIN_PX),
                            height: Val::Px(HULL_BAR_SIZE.y),
                            margin: UiRect::left(Val::Auto),
                            ..default()
                        },
                        BackgroundColor(Color::NONE),
                        Pickable::IGNORE,
                        children![(
                            Name::new("InsetLockHullFill"),
                            TargetInsetLockPartType::HullFill,
                            Node {
                                width: Val::Percent(100.0),
                                height: Val::Percent(100.0),
                                ..default()
                            },
                            BackgroundColor(Color::NONE),
                            Pickable::IGNORE,
                        )],
                    ),
                ],
            ),
            (
                Name::new("InsetLockLine2"),
                Node {
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(metrics::GAP_L),
                    ..default()
                },
                Pickable::IGNORE,
                children![
                    lock_text(TargetInsetLockPartType::Range, font),
                    lock_text(TargetInsetLockPartType::Closing, font),
                    (
                        Name::new("InsetLockTimer"),
                        Node {
                            column_gap: Val::Px(metrics::GAP_S),
                            ..default()
                        },
                        Pickable::IGNORE,
                        children![
                            lock_text(TargetInsetLockPartType::TimerLabel, font),
                            lock_text(TargetInsetLockPartType::TimerValue, font),
                        ],
                    ),
                ],
            ),
        ],
    )
}

/// Drives the target inset: the offscreen RTT scope panel that frames the
/// combat or travel target, its lock lines, armed corner ticks, NO-SIGNAL
/// cover and kill cam, plus the fine-locked section highlight.
/// Inits [`TargetInsetRenderTarget`], registers the inset types, adds the
/// [`InsetZoomable`] tagging observers, and runs `drive_inset_camera`,
/// `drive_inset_frame_state`, `drive_lock_lines`, `paint_lock_lines`,
/// `pulse_no_signal` and `sync_section_highlight` in Update within
/// [`super::NovaHudSystems`].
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
        app.register_type::<TargetInsetLockPartType>();
        app.register_type::<TargetInsetLockLines>();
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
                // Commands. The lock lines and the DESTROYED ribbon read that
                // component, so the sync point lets them see it the same
                // frame: no travel lines sit over a kill-cam image.
                (
                    drive_inset_camera,
                    ApplyDeferred,
                    (
                        drive_inset_frame_state,
                        (drive_lock_lines, paint_lock_lines).chain(),
                        show_confirmed_destruction,
                    ),
                )
                    .chain(),
                flash_locked_target_neutralized,
                pulse_no_signal,
                sync_section_highlight,
                (clear_the_status_bar, cut_the_inset_to_its_room).chain(),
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

/// The panel's height (px) with its top at `top` in a view `view` high, with the
/// dialogue box's top edge at `talk_top`: whole while it clears the middle of
/// the view and the box, cut to end above them otherwise, and never under
/// [`INSET_MIN_HEIGHT_PX`].
fn inset_height_px(top: f32, view: f32, talk_top: Option<f32>) -> f32 {
    let middle = view / 2.0 - INSET_CENTRE_GAP_PX;
    let end = talk_top.map_or(middle, |talk| middle.min(talk - metrics::GAP));
    (end - top).clamp(INSET_MIN_HEIGHT_PX, INSET_PANEL_PX)
}

/// Where an item `size` px high starts in a panel `height` px high: at `usual`,
/// or in the middle of the room above the lock lines if it would reach them
/// there.
fn top_above_the_lines(height: f32, usual: f32, size: f32) -> f32 {
    let room = height - INSET_BORDER_PX * 2.0 - INSET_LINES_PX;
    if usual + size <= room {
        usual
    } else {
        ((room - size) / 2.0).max(0.0)
    }
}

/// The top and the side (px) of the NO-SIGNAL square in a panel `height` px high.
fn no_signal_box_px(height: f32) -> (f32, f32) {
    let inner = height - INSET_BORDER_PX * 2.0;
    let side = NO_SIGNAL_BOX_PX.min((inner - INSET_LINES_PX) * NO_SIGNAL_BOX_SHARE);
    (
        top_above_the_lines(height, (inner - side) / 2.0, side),
        side,
    )
}

/// The top (px) of the `DESTROYED` and `WRECK` ribbons in a panel `height` px
/// high.
fn ribbon_top_px(height: f32) -> f32 {
    let inner = height - INSET_BORDER_PX * 2.0;
    top_above_the_lines(height, inner * 0.44, INSET_RIBBON_PX)
}

/// Cut the inset's height in a small view and while somebody talks under it, so
/// it covers neither the player's ship nor the words. The picture keeps its
/// scale and loses its top and bottom; the NO-SIGNAL square and the ribbons stay
/// above the lock lines.
fn cut_the_inset_to_its_room(
    q_talk: Query<(&ComputedNode, &UiGlobalTransform, &InheritedVisibility), With<CommsBox>>,
    mut q_inset: Query<
        (
            &mut Node,
            &mut ImageNode,
            &ComputedNode,
            &UiGlobalTransform,
            &ComputedUiRenderTargetInfo,
        ),
        With<TargetInsetHudMarker>,
    >,
    mut q_square: Query<
        &mut Node,
        (
            With<TargetInsetNoSignalPulseMarker>,
            Without<TargetInsetHudMarker>,
        ),
    >,
    mut q_ribbons: Query<
        &mut Node,
        (
            Or<(
                With<TargetInsetDestroyedFlashMarker>,
                With<TargetInsetNeutralizedFlashMarker>,
            )>,
            Without<TargetInsetHudMarker>,
            Without<TargetInsetNoSignalPulseMarker>,
        ),
    >,
) {
    for (mut node, mut image, laid_out, place, target) in &mut q_inset {
        let view = target.logical_size().y;
        // Before the first layout there is no view to fit into.
        if view <= 0.0 {
            continue;
        }
        let left = place.translation.x - laid_out.size().x / 2.0;
        let talk_top = q_talk
            .iter()
            .filter(|(talk, at, visible)| {
                visible.get() && at.translation.x + talk.size().x / 2.0 > left
            })
            .map(|(talk, at, _)| {
                (at.translation.y - talk.size().y / 2.0) * talk.inverse_scale_factor
            })
            .reduce(f32::min);
        let Val::Px(top) = node.top else {
            continue;
        };
        let height = inset_height_px(top, view, talk_top);
        if node.height == Val::Px(height) {
            continue;
        }
        node.height = Val::Px(height);
        image.rect = (height < INSET_PANEL_PX).then(|| {
            Rect::from_center_size(
                Vec2::splat(INSET_PANEL_PX / 2.0),
                Vec2::new(INSET_PANEL_PX, height),
            )
        });
        let (square_top, side) = no_signal_box_px(height);
        for mut square in &mut q_square {
            square.width = Val::Px(side);
            square.height = Val::Px(side);
            square.margin.top = Val::Px(square_top);
        }
        for mut ribbon in &mut q_ribbons {
            ribbon.top = Val::Px(ribbon_top_px(height));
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

/// The inset camera bundle. Order -1 renders it before the main (order 0)
/// window camera into its own image target. Carries `PostProcessingCamera` so
/// its tonemapping/bloom look matches the main view (thruster glow, explosions);
/// no skybox (see [`INSET_CLEAR_COLOR`]); its pose is the shared
/// [`inset_camera_pose`].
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Reflect)]
pub enum InsetSlotType {
    /// The [`CombatLock`]: hostility, neutralization and the kill cam.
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
/// red border + the armed corner ticks; safe = quiet steel, no ticks.
fn drive_inset_frame_state(
    q_player: Query<&WeaponsHot, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>,
    mut q_frame: Query<&mut BorderColor, With<TargetInsetHudMarker>>,
    mut q_ticks: Query<
        &mut Visibility,
        (
            With<TargetInsetArmedTickMarker>,
            Without<TargetInsetHudMarker>,
        ),
    >,
) {
    let Some(hot) = q_player.iter().next() else {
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
}

/// The facts the lock lines read off one target, before any formatting.
#[derive(Debug, Clone, PartialEq)]
pub struct LockFacts {
    /// The lock slot the view shows.
    pub slot: InsetSlotType,
    /// The target entity, matched against the GOTO's goal.
    pub target: Entity,
    /// The target's [`ContactName`]. `None` reads `CONTACT`.
    pub name: Option<String>,
    /// The short status, from [`lock_status`].
    pub status: Option<LockStatusType>,
    /// The target's hit points as a share in `[0, 1]`. `None` for a body
    /// with no hit points.
    pub hull: Option<f32>,
    /// Centre range, world units.
    pub range: f32,
    /// Closing speed, world units per second, positive while closing.
    /// `None` while either body has no velocity.
    pub closing: Option<f32>,
    /// Seconds until your soonest torpedo reaches the combat target.
    pub torpedo_tti: Option<f32>,
    /// The GOTO leg's tracked goal and its arrival estimate in seconds.
    pub goto: Option<(Entity, f32)>,
}

/// Builds the two lock lines from `facts`. Only a combat lock carries the
/// hull bar and TTI; only a travel lock that the GOTO flies to carries ETA.
/// World units cross into meters here, once.
pub fn lock_lines(facts: LockFacts) -> LockLines {
    let combat = facts.slot == InsetSlotType::Combat;
    let timer = if combat {
        facts.torpedo_tti.map(LockTimerType::Tti)
    } else {
        facts
            .goto
            .filter(|(goal, _)| *goal == facts.target)
            .map(|(_, seconds)| LockTimerType::Eta(seconds))
    };
    LockLines {
        slot: facts.slot,
        name: facts.name.unwrap_or_else(|| "CONTACT".to_string()),
        status: facts.status,
        hull: facts
            .hull
            .filter(|_| combat)
            .map(|hull| hull.clamp(0.0, 1.0)),
        range: nova_ui::units::distance(Meters::from_engine(facts.range)),
        closing: facts.closing.map(|closing| {
            let closing = MetersPerSecond::from_engine(closing);
            // The sign says closing or opening, so a speed that prints as
            // zero reads `+0.0`, never `-0.0`.
            let closing = if closing.get().abs() < CLOSING_ZERO_MPS {
                MetersPerSecond(0.0)
            } else {
                closing
            };
            nova_ui::units::closing_speed(closing)
        }),
        timer,
    }
}

/// What a target is, for its status word.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LockKind {
    /// A spaceship root.
    pub ship: bool,
    /// A station.
    pub station: bool,
    /// You own it: an owned station, an owned ship or a fleet ship.
    pub owned: bool,
    /// Neutralized or derelict.
    pub dead: bool,
    /// A nav beacon.
    pub beacon: bool,
    /// An asteroid.
    pub rock: bool,
    /// A planet.
    pub planet: bool,
}

/// The status word for a target of `kind` at `hostility` in lock `slot`.
/// A combat lock on a ship reads its hostility, or WRECK in that hostility's
/// tone. Every other lock reads what the body is: a wreck first, then owned,
/// a station, a beacon, a ship's hostility, a rock or a planet.
pub fn lock_status(
    slot: InsetSlotType,
    kind: LockKind,
    hostility: HostilityType,
) -> Option<LockStatusType> {
    if slot == InsetSlotType::Combat && kind.ship {
        return Some(if kind.dead {
            LockStatusType::Wreck(Some(hostility))
        } else {
            LockStatusType::Hostility(hostility)
        });
    }
    if kind.dead && (kind.ship || kind.station) {
        Some(LockStatusType::Wreck(None))
    } else if kind.owned {
        Some(LockStatusType::Owned)
    } else if kind.station {
        Some(LockStatusType::Station)
    } else if kind.beacon {
        Some(LockStatusType::Beacon)
    } else if kind.ship {
        Some(LockStatusType::Hostility(hostility))
    } else if kind.rock {
        Some(LockStatusType::Rock)
    } else if kind.planet {
        Some(LockStatusType::Planet)
    } else {
        None
    }
}

/// The target's hit points as a share, or `None` for a body that has none.
fn hull_share(health: &Health) -> Option<f32> {
    (health.max > 0.0).then(|| (health.current / health.max).clamp(0.0, 1.0))
}

/// Everything the lock lines read off the shown target.
#[derive(QueryData)]
struct LockTargetQuery {
    name: Option<&'static Name>,
    identity: Option<&'static HullIdentity>,
    allegiance: Option<&'static Allegiance>,
    retaliation: Option<&'static RetaliationTarget>,
    health: Option<&'static Health>,
    type_name: Option<&'static EntityTypeName>,
    ship: Has<SpaceshipRootMarker>,
    station: Has<StationMarker>,
    owned_station: Has<OwnedStationMarker>,
    owned_ship: Has<OwnedShipMarker>,
    fleet: Has<PlayerFleetMarker>,
    neutralized: Has<NeutralizedMarker>,
    derelict: Has<DerelictShipMarker>,
    beacon: Has<BeaconMarker>,
    transform: &'static GlobalTransform,
    velocity: Option<&'static LinearVelocity>,
}

/// The player ship and the target facts the lock lines read. The inset's
/// slab and the process channel's player view both build lines through it,
/// so the two cannot disagree on a lock.
#[derive(SystemParam)]
pub struct PlayerLockLines<'w, 's> {
    player: Query<
        'w,
        's,
        (
            Entity,
            Option<&'static Allegiance>,
            &'static CombatLock,
            &'static TravelLock,
            &'static GlobalTransform,
            Option<&'static LinearVelocity>,
            Option<&'static ManeuverTelemetry>,
        ),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
    alive: Query<'w, 's, Entity>,
    targets: Query<'w, 's, LockTargetQuery>,
    torpedo_eta: Option<Res<'w, PlayerTorpedoEta>>,
}

impl PlayerLockLines<'_, '_> {
    /// The lock the inset shows and its lines: a live combat target, else a
    /// live travel target ([`inset_subject`]). `None` with no player ship,
    /// no live lock, or a target the lines cannot read.
    fn subject(&self) -> Option<LockLines> {
        let (_, _, combat, travel, ..) = self.player.iter().next()?;
        let (slot, target) = inset_subject(combat, travel, &self.alive)?;
        self.lines_for(slot, target)
    }

    /// The player's lock in `slot` and its lines, read as the inset reads
    /// the lock it shows. `None` while that lock is empty, on a despawned
    /// body, or there is no player ship.
    pub fn lines(&self, slot: InsetSlotType) -> Option<(Entity, LockLines)> {
        let (_, _, combat, travel, ..) = self.player.iter().next()?;
        let lock = match slot {
            InsetSlotType::Combat => combat.0,
            InsetSlotType::Travel => travel.0,
        };
        let target = lock.filter(|target| self.alive.contains(*target))?;
        Some((target, self.lines_for(slot, target)?))
    }

    fn lines_for(&self, slot: InsetSlotType, target: Entity) -> Option<LockLines> {
        let (player, player_allegiance, _, _, ship_transform, ship_vel, telemetry) =
            self.player.iter().next()?;
        let item = self.targets.get(target).ok()?;
        // The player's ship flies no civilization, so a civilization
        // edge never decides a pair with it.
        let hostility = ship_hostility(
            HostilityParty {
                entity: player,
                allegiance: player_allegiance,
                retaliation: None,
                civilization: None,
            },
            HostilityParty {
                entity: target,
                allegiance: item.allegiance,
                retaliation: item.retaliation,
                civilization: None,
            },
        );
        let type_name = item.type_name.map(|name| name.0.as_str());
        let kind = LockKind {
            ship: item.ship,
            station: item.station,
            owned: item.owned_station || item.owned_ship || item.fleet,
            dead: item.neutralized || item.derelict,
            beacon: item.beacon,
            rock: type_name == Some(ASTEROID_TYPE_NAME),
            planet: type_name == Some(PLANET_TYPE_NAME),
        };
        let ship_pos = ship_transform.translation();
        let target_pos = item.transform.translation();
        let closing = match (ship_vel, item.velocity) {
            (Some(ship_vel), Some(target_vel)) => {
                sight_closing_speed(ship_pos, **ship_vel, target_pos, **target_vel)
            }
            _ => None,
        };
        Some(lock_lines(LockFacts {
            slot,
            target,
            name: ContactName::of(item.name, item.identity).map(|name| name.to_string()),
            status: lock_status(slot, kind, hostility),
            hull: item.health.and_then(hull_share),
            range: ship_pos.distance(target_pos),
            closing,
            torpedo_tti: self
                .torpedo_eta
                .as_deref()
                .and_then(|eta| eta.0)
                .map(|eta| eta.seconds),
            goto: telemetry.and_then(|telemetry| Some((telemetry.goal_entity?, telemetry.eta?))),
        }))
    }
}

/// Writes the [`inset_subject`] target's [`LockLines`] onto the slab. No
/// lines while no lock shows or while the kill cam films the destroyed
/// combat target: the plugin's sync point after `drive_inset_camera` makes a
/// kill cam started this frame visible here.
fn drive_lock_lines(
    locks: PlayerLockLines,
    q_kill_cam: Query<(), (With<TargetInsetHudMarker>, With<TargetInsetKillCam>)>,
    mut q_slab: Query<&mut TargetInsetLockLines>,
) {
    let lines = if q_kill_cam.is_empty() {
        locks.subject()
    } else {
        None
    };
    for mut slab in &mut q_slab {
        if slab.0 != lines {
            slab.0 = lines.clone();
        }
    }
}

/// Closing speed (positive when approaching) of `target` relative to `ship`
/// along the line of sight, in world units per second, or `None` when the
/// two positions coincide (no line of sight to project onto). The Map's
/// Closing and Opening read it too.
pub fn sight_closing_speed(
    ship_pos: Vec3,
    ship_vel: Vec3,
    target_pos: Vec3,
    target_vel: Vec3,
) -> Option<f32> {
    let los_dir = (target_pos - ship_pos).try_normalize()?;
    Some(-(target_vel - ship_vel).dot(los_dir))
}

/// Paints every lock-line part from its slab's [`TargetInsetLockLines`] and
/// the active theme. Values take the reading ink and labels the secondary
/// ink; the status word and the hull bar take the status tone. A hostile
/// combat lock writes its name in the threat ink.
fn paint_lock_lines(
    theme: Res<ActiveUiTheme>,
    q_slabs: Query<&TargetInsetLockLines>,
    q_up: Query<&ChildOf>,
    mut q_parts: Query<(
        Entity,
        &TargetInsetLockPartType,
        &mut Node,
        Option<&mut Text>,
        Option<&mut TextColor>,
        Option<&mut BackgroundColor>,
    )>,
) {
    for (part, kind, mut node, text, ink, fill) in &mut q_parts {
        let Some(lines) = q_up
            .iter_ancestors(part)
            .chain(std::iter::once(part))
            .find_map(|entity| q_slabs.get(entity).ok())
        else {
            continue;
        };
        let Some(lines) = &lines.0 else {
            if *kind == TargetInsetLockPartType::Slab {
                show(&mut node, false);
            }
            continue;
        };
        let tone = lines
            .status
            .map_or(UiColorType::TextSecondary, LockStatusType::tone);
        let (word, color, shown) = match kind {
            TargetInsetLockPartType::Slab => {
                show(&mut node, true);
                continue;
            }
            TargetInsetLockPartType::Name => {
                let color = if lines.threat() {
                    nova_ui::hud::ChipTone::Threat.text(&theme)
                } else {
                    theme.color(UiColorType::Text)
                };
                (lines.name.clone(), color, true)
            }
            TargetInsetLockPartType::Status => (
                lines
                    .status
                    .map(LockStatusType::word)
                    .unwrap_or_default()
                    .to_string(),
                theme.color(tone),
                lines.status.is_some(),
            ),
            TargetInsetLockPartType::HullTrack => {
                show(&mut node, lines.hull.is_some());
                if let Some(mut fill) = fill {
                    fill.set_if_neq(BackgroundColor(
                        theme.color_alpha(tone, theme.meter_track_alpha()),
                    ));
                }
                continue;
            }
            TargetInsetLockPartType::HullFill => {
                let width = Val::Percent(lines.hull.unwrap_or(0.0) * 100.0);
                if node.width != width {
                    node.width = width;
                }
                if let Some(mut fill) = fill {
                    fill.set_if_neq(BackgroundColor(theme.color(tone)));
                }
                continue;
            }
            TargetInsetLockPartType::Range => (
                lines.range.clone(),
                theme.color(UiColorType::TextBody),
                true,
            ),
            TargetInsetLockPartType::Closing => (
                lines.closing.clone().unwrap_or_default(),
                theme.color(UiColorType::TextBody),
                lines.closing.is_some(),
            ),
            TargetInsetLockPartType::TimerLabel => (
                lines
                    .timer
                    .map(LockTimerType::label)
                    .unwrap_or_default()
                    .to_string(),
                theme.color(UiColorType::TextSecondary),
                lines.timer.is_some(),
            ),
            TargetInsetLockPartType::TimerValue => (
                lines.timer.map(LockTimerType::value).unwrap_or_default(),
                theme.color(UiColorType::TextBody),
                lines.timer.is_some(),
            ),
        };
        show(&mut node, shown);
        if let Some(mut text) = text {
            if text.0 != word {
                text.0 = word;
            }
        }
        if let Some(mut ink) = ink {
            ink.set_if_neq(TextColor(color));
        }
    }
}

/// Shows or collapses a part, so a hidden part takes no room in its line.
fn show(node: &mut Mut<Node>, shown: bool) {
    let display = if shown { Display::Flex } else { Display::None };
    if node.display != display {
        node.display = display;
    }
}

/// Confirm neutralization only for the player's held target. Other ships can
/// defeat each other outside the player's view; those transitions must not
/// produce player-facing credit. The persistent lock lines and hollow world marker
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
    use super::*;

    #[test]
    fn the_no_signal_cover_hides_the_previous_target_frame() {
        let mut world = World::new();
        world.spawn(target_inset_hud(Handle::default()));

        let cover = world
            .query_filtered::<&BackgroundColor, With<TargetInsetNoSignalMarker>>()
            .single(&world)
            .expect("the inset has one no-signal cover");
        assert_eq!(
            cover.0.alpha(),
            1.0,
            "the last frame must not bleed through"
        );
    }

    #[test]
    fn the_lock_view_gives_the_dialogue_box_its_room_but_keeps_its_lines() {
        assert_eq!(inset_height_px(16.0, 720.0, None), INSET_PANEL_PX);
        assert_eq!(inset_height_px(16.0, 720.0, Some(600.0)), INSET_PANEL_PX);
        assert_eq!(
            inset_height_px(16.0, 720.0, Some(180.0)),
            180.0 - metrics::GAP - 16.0
        );
        assert_eq!(
            inset_height_px(16.0, 720.0, Some(40.0)),
            INSET_MIN_HEIGHT_PX
        );
    }

    #[test]
    fn the_lock_view_ends_above_the_middle_of_a_small_view() {
        // 640x600 at 150 %.
        assert_eq!(
            inset_height_px(16.0, 400.0, None),
            200.0 - INSET_CENTRE_GAP_PX - 16.0
        );
        assert_eq!(inset_height_px(16.0, 200.0, None), INSET_MIN_HEIGHT_PX);
    }

    #[test]
    fn the_square_and_the_ribbons_stay_above_the_lock_lines() {
        assert_eq!(no_signal_box_px(INSET_PANEL_PX), (102.0, NO_SIGNAL_BOX_PX));
        // The heights of the whole panel, a middle one, and 640x600 at 150 %.
        for height in [INSET_PANEL_PX, 160.0, 120.0, 97.0] {
            let lines = height - INSET_BORDER_PX * 2.0 - INSET_LINES_PX;
            let (top, side) = no_signal_box_px(height);
            assert!(side >= 24.0, "a {side} px square in a {height} px panel");
            assert!(top + side <= lines, "the square in a {height} px panel");
            assert!(
                ribbon_top_px(height) + INSET_RIBBON_PX <= lines,
                "the ribbon in a {height} px panel"
            );
        }
    }
}
