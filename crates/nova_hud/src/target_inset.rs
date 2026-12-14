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
/// holds steady instead of blinking during a sweep across it. Text-free: a
/// near-opaque dark cover with a pulsing hollow square.
const NO_SIGNAL_COVER_COLOR: Color = Color::srgba(0.02, 0.02, 0.035, 0.96);
const NO_SIGNAL_PULSE_HZ: f32 = 1.6;
const NO_SIGNAL_BOX_PX: f32 = 48.0;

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
                Text::new("WRECK"),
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
    use bevy::ecs::system::RunSystemOnce;

    use super::*;

    // -- lock lines --

    /// The longest pair of lines this rig can write: a long name, the
    /// longest status word, the hull bar and a full second line.
    fn long_lines() -> LockLines {
        LockLines {
            slot: InsetSlotType::Combat,
            name: "RAIDER 1".to_string(),
            status: Some(LockStatusType::Wreck(Some(HostilityType::Hostile))),
            hull: Some(0.4),
            range: "12.50 km".to_string(),
            closing: Some("+100.0 m/s".to_string()),
            timer: Some(LockTimerType::Tti(12.4)),
        }
    }

    fn lock_part(world: &mut World, part: TargetInsetLockPartType) -> Entity {
        world
            .query::<(Entity, &TargetInsetLockPartType)>()
            .iter(world)
            .find(|(_, kind)| **kind == part)
            .map(|(entity, _)| entity)
            .expect("the part exists")
    }

    fn lock_slab(world: &mut World) -> Entity {
        lock_part(world, TargetInsetLockPartType::Slab)
    }

    /// The lines sit on the inside of the bottom edge, so their slab must
    /// stay clear of every armed corner tick and inside the panel.
    #[test]
    fn the_lock_lines_clear_the_corner_brackets() {
        use crate::chip_layout_rig::{chip_layout_app, measure, settle};

        let mut app = chip_layout_app();
        let panel = app
            .world_mut()
            .spawn(target_inset_hud(Handle::<Image>::default()))
            .id();
        let slab = lock_slab(app.world_mut());
        app.world_mut()
            .entity_mut(slab)
            .insert(TargetInsetLockLines(Some(long_lines())));
        app.world_mut().run_system_once(paint_lock_lines).unwrap();
        settle(&mut app);

        let slab_rect = measure(&app, slab).rect;
        assert!(
            slab_rect.width() > 0.0,
            "delivery guard: the lines were laid out"
        );
        let panel_rect = measure(&app, panel).rect;
        assert!(
            panel_rect.contains(slab_rect.min) && panel_rect.contains(slab_rect.max),
            "the lines {slab_rect:?} leave the panel {panel_rect:?}"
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
                tick_rect.intersect(slab_rect).is_empty(),
                "the lines {slab_rect:?} cover the tick {tick_rect:?}"
            );
        }
    }

    fn facts(slot: InsetSlotType, target: Entity) -> LockFacts {
        LockFacts {
            slot,
            target,
            name: Some("RAIDER".to_string()),
            status: Some(LockStatusType::Hostility(HostilityType::Hostile)),
            hull: Some(0.75),
            range: 150.0,
            closing: Some(4.2),
            torpedo_tti: Some(3.24),
            goto: Some((target, 41.6)),
        }
    }

    #[test]
    fn a_combat_lock_reads_its_hull_and_torpedo_time_to_impact() {
        let target = Entity::from_raw_u32(7).unwrap();
        assert_eq!(
            lock_lines(facts(InsetSlotType::Combat, target)),
            LockLines {
                slot: InsetSlotType::Combat,
                name: "RAIDER".to_string(),
                status: Some(LockStatusType::Hostility(HostilityType::Hostile)),
                hull: Some(0.75),
                range: "1.50 km".to_string(),
                closing: Some("+42.0 m/s".to_string()),
                timer: Some(LockTimerType::Tti(3.24)),
            },
            "a GOTO to the combat target gives no ETA"
        );
        assert_eq!(LockTimerType::Tti(3.24).value(), "3.2 s");
    }

    #[test]
    fn a_travel_lock_the_goto_flies_to_reads_its_arrival() {
        let target = Entity::from_raw_u32(7).unwrap();
        let lines = lock_lines(LockFacts {
            status: Some(LockStatusType::Station),
            ..facts(InsetSlotType::Travel, target)
        });
        assert_eq!(lines.status, Some(LockStatusType::Station));
        assert_eq!(lines.hull, None, "only a combat lock carries the hull bar");
        assert_eq!(
            lines.timer,
            Some(LockTimerType::Eta(41.6)),
            "ETA, never the torpedo TTI"
        );
        assert_eq!(LockTimerType::Eta(41.6).value(), "42 s");
        assert_eq!(lines.range, "1.50 km");
    }

    #[test]
    fn a_travel_lock_with_no_goto_to_it_has_no_arrival() {
        let target = Entity::from_raw_u32(7).unwrap();
        let elsewhere = Entity::from_raw_u32(8).unwrap();
        let no_goto = lock_lines(LockFacts {
            goto: None,
            ..facts(InsetSlotType::Travel, target)
        });
        assert_eq!(no_goto.timer, None);
        let goto_elsewhere = lock_lines(LockFacts {
            goto: Some((elsewhere, 12.0)),
            ..facts(InsetSlotType::Travel, target)
        });
        assert_eq!(
            goto_elsewhere.timer, None,
            "an arrival at another body is not this lock's ETA"
        );
        let unnamed = lock_lines(LockFacts {
            name: None,
            closing: None,
            ..facts(InsetSlotType::Travel, target)
        });
        assert_eq!(unnamed.name, "CONTACT");
        assert_eq!(unnamed.closing, None, "no velocity, no closing speed");
    }

    #[test]
    fn a_body_at_rest_closes_at_plus_zero() {
        let target = Entity::from_raw_u32(7).unwrap();
        let resting = lock_lines(LockFacts {
            closing: Some(-0.001),
            ..facts(InsetSlotType::Travel, target)
        });
        assert_eq!(resting.closing.as_deref(), Some("+0.0 m/s"));
        let opening = lock_lines(LockFacts {
            closing: Some(-1.0),
            ..facts(InsetSlotType::Travel, target)
        });
        assert_eq!(opening.closing.as_deref(), Some("-10.0 m/s"));
    }

    #[test]
    fn the_status_names_what_the_body_is_and_a_combat_ship_its_side() {
        use InsetSlotType::{Combat, Travel};
        let ship = LockKind {
            ship: true,
            ..default()
        };
        assert_eq!(
            lock_status(Combat, ship, HostilityType::Hostile),
            Some(LockStatusType::Hostility(HostilityType::Hostile))
        );
        assert_eq!(
            lock_status(
                Combat,
                LockKind { dead: true, ..ship },
                HostilityType::Hostile
            ),
            Some(LockStatusType::Wreck(Some(HostilityType::Hostile))),
            "a combat lock on a dead hull keeps its side's tone"
        );
        let travel = |kind: LockKind| lock_status(Travel, kind, HostilityType::Neutral);
        assert_eq!(
            travel(LockKind {
                dead: true,
                owned: true,
                ..ship
            }),
            Some(LockStatusType::Wreck(None)),
            "a dead hull is a wreck before it is yours"
        );
        assert_eq!(
            travel(LockKind {
                owned: true,
                station: true,
                ..default()
            }),
            Some(LockStatusType::Owned)
        );
        assert_eq!(
            travel(LockKind {
                station: true,
                ..default()
            }),
            Some(LockStatusType::Station)
        );
        assert_eq!(
            travel(LockKind {
                beacon: true,
                ..default()
            }),
            Some(LockStatusType::Beacon)
        );
        assert_eq!(
            travel(ship),
            Some(LockStatusType::Hostility(HostilityType::Neutral))
        );
        assert_eq!(
            travel(LockKind {
                rock: true,
                ..default()
            }),
            Some(LockStatusType::Rock)
        );
        assert_eq!(
            lock_status(
                Combat,
                LockKind {
                    rock: true,
                    ..default()
                },
                HostilityType::Neutral
            ),
            Some(LockStatusType::Rock),
            "a combat lock on a rock reads ROCK"
        );
        assert_eq!(
            travel(LockKind {
                planet: true,
                ..default()
            }),
            Some(LockStatusType::Planet)
        );
        assert_eq!(travel(LockKind::default()), None);
    }

    #[test]
    fn closing_speed_sign_convention() {
        let ship = Vec3::ZERO;
        let target = Vec3::new(0.0, 0.0, -100.0);
        // Target flying toward the ship (+z): closing, positive.
        assert_eq!(
            sight_closing_speed(ship, Vec3::ZERO, target, Vec3::new(0.0, 0.0, 50.0)),
            Some(50.0)
        );
        // Target flying away (-z): opening, negative.
        assert_eq!(
            sight_closing_speed(ship, Vec3::ZERO, target, Vec3::new(0.0, 0.0, -50.0)),
            Some(-50.0)
        );
        // Pure crossing motion: no closing component.
        assert_eq!(
            sight_closing_speed(ship, Vec3::ZERO, target, Vec3::new(50.0, 0.0, 0.0)),
            Some(0.0)
        );
        // Coincident bodies have no line of sight.
        assert_eq!(sight_closing_speed(ship, Vec3::ZERO, ship, Vec3::Z), None);
    }

    /// The painter writes words and inks from the theme, collapses the parts
    /// a lock lacks, and hides the slab while no lock shows.
    #[test]
    fn the_lock_lines_paint_from_the_theme_and_collapse_missing_parts() {
        let mut world = World::new();
        world.init_resource::<ActiveUiTheme>();
        world.spawn(target_inset_hud(Handle::default()));
        let slab = lock_slab(&mut world);
        let text = |world: &mut World, part| {
            let entity = lock_part(world, part);
            world.entity(entity).get::<Text>().unwrap().0.clone()
        };
        let ink = |world: &mut World, part| {
            let entity = lock_part(world, part);
            world.entity(entity).get::<TextColor>().unwrap().0
        };
        let shown = |world: &mut World, part| {
            let entity = lock_part(world, part);
            world.entity(entity).get::<Node>().unwrap().display != Display::None
        };

        world.run_system_once(paint_lock_lines).unwrap();
        assert!(!shown(&mut world, TargetInsetLockPartType::Slab));

        world
            .entity_mut(slab)
            .insert(TargetInsetLockLines(Some(long_lines())));
        world.run_system_once(paint_lock_lines).unwrap();
        let theme = world.resource::<ActiveUiTheme>().clone();
        assert!(shown(&mut world, TargetInsetLockPartType::Slab));
        assert_eq!(text(&mut world, TargetInsetLockPartType::Name), "RAIDER 1");
        assert_eq!(
            ink(&mut world, TargetInsetLockPartType::Name),
            nova_ui::hud::ChipTone::Threat.text(&theme),
            "a hostile combat lock names in the threat ink"
        );
        assert_eq!(text(&mut world, TargetInsetLockPartType::Status), "WRECK");
        assert_eq!(
            ink(&mut world, TargetInsetLockPartType::Status),
            theme.color(UiColorType::Danger)
        );
        assert_eq!(text(&mut world, TargetInsetLockPartType::Range), "12.50 km");
        assert_eq!(text(&mut world, TargetInsetLockPartType::TimerLabel), "TTI");
        assert_eq!(
            text(&mut world, TargetInsetLockPartType::TimerValue),
            "12.4 s"
        );
        assert!(shown(&mut world, TargetInsetLockPartType::HullTrack));
        let fill = lock_part(&mut world, TargetInsetLockPartType::HullFill);
        assert_eq!(
            world.entity(fill).get::<Node>().unwrap().width,
            Val::Percent(40.0)
        );

        world
            .entity_mut(slab)
            .insert(TargetInsetLockLines(Some(LockLines {
                slot: InsetSlotType::Travel,
                name: "DEPOT".to_string(),
                status: Some(LockStatusType::Owned),
                hull: None,
                range: "800 m".to_string(),
                closing: None,
                timer: None,
            })));
        world.run_system_once(paint_lock_lines).unwrap();
        assert_eq!(
            ink(&mut world, TargetInsetLockPartType::Name),
            theme.color(UiColorType::Text)
        );
        assert_eq!(
            ink(&mut world, TargetInsetLockPartType::Status),
            theme.color(UiColorType::Nav)
        );
        for part in [
            TargetInsetLockPartType::HullTrack,
            TargetInsetLockPartType::Closing,
            TargetInsetLockPartType::TimerLabel,
            TargetInsetLockPartType::TimerValue,
        ] {
            assert!(!shown(&mut world, part), "{part:?} collapses");
        }

        world.entity_mut(slab).insert(TargetInsetLockLines(None));
        world.run_system_once(paint_lock_lines).unwrap();
        assert!(!shown(&mut world, TargetInsetLockPartType::Slab));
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
    fn the_frame_carries_the_safety_state() {
        let mut world = World::new();
        let player = world
            .spawn((
                SpaceshipRootMarker,
                PlayerSpaceshipMarker,
                WeaponsHot(false),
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

        // Safe: neutral frame, no ticks.
        world.run_system_once(drive_inset_frame_state).unwrap();
        assert_eq!(
            *world.entity(frame).get::<BorderColor>().unwrap(),
            BorderColor::all(INSET_BORDER_SAFE_COLOR)
        );
        assert_eq!(
            *world.entity(tick).get::<Visibility>().unwrap(),
            Visibility::Hidden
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
    }

    #[test]
    fn a_combat_lock_reads_its_side_and_keeps_it_when_neutralized() {
        let mut world = World::new();
        let target = world
            .spawn((
                Name::new("SCAVENGER"),
                SpaceshipRootMarker,
                Allegiance::Enemy,
                Health {
                    current: 30.0,
                    max: 120.0,
                },
                GlobalTransform::from_translation(Vec3::new(0.0, 0.0, -100.0)),
            ))
            .id();
        let player = world
            .spawn((
                SpaceshipRootMarker,
                PlayerSpaceshipMarker,
                GlobalTransform::IDENTITY,
                CombatLock(Some(target)),
                TravelLock(None),
            ))
            .id();
        world.insert_resource(PlayerTorpedoEta(Some(TorpedoEta {
            torpedo: player,
            seconds: 6.0,
        })));
        let slab = world.spawn(TargetInsetLockLines::default()).id();
        let lines = |world: &mut World| {
            world.run_system_once(drive_lock_lines).unwrap();
            world
                .entity(slab)
                .get::<TargetInsetLockLines>()
                .unwrap()
                .0
                .clone()
        };

        assert_eq!(
            lines(&mut world),
            Some(LockLines {
                slot: InsetSlotType::Combat,
                name: "SCAVENGER".to_string(),
                status: Some(LockStatusType::Hostility(HostilityType::Hostile)),
                hull: Some(0.25),
                range: "1.00 km".to_string(),
                closing: None,
                timer: Some(LockTimerType::Tti(6.0)),
            }),
            "the lines show at lock time"
        );

        world.entity_mut(target).insert(NeutralizedMarker);
        assert_eq!(
            lines(&mut world).and_then(|lines| lines.status),
            Some(LockStatusType::Wreck(Some(HostilityType::Hostile))),
            "neutralization is combat state, not allegiance"
        );
        world
            .entity_mut(target)
            .remove::<NeutralizedMarker>()
            .insert(DerelictShipMarker);
        assert_eq!(
            lines(&mut world).and_then(|lines| lines.status),
            Some(LockStatusType::Wreck(Some(HostilityType::Hostile))),
            "a derelict reads the same word as a neutralized ship"
        );
        assert_eq!(
            world.entity(player).get::<CombatLock>().unwrap().0,
            Some(target),
            "the wreck remains locked"
        );

        world.get_mut::<CombatLock>(player).unwrap().0 = None;
        assert_eq!(lines(&mut world), None, "no lock clears the lines");
    }

    #[test]
    fn a_travel_lock_reads_the_goto_arrival_only_for_its_own_target() {
        let mut world = World::new();
        let station = world
            .spawn((
                Name::new("DEPOT"),
                StationMarker,
                GlobalTransform::from_translation(Vec3::new(0.0, 0.0, -80.0)),
            ))
            .id();
        let player = world
            .spawn((
                SpaceshipRootMarker,
                PlayerSpaceshipMarker,
                GlobalTransform::IDENTITY,
                CombatLock(None),
                TravelLock(Some(station)),
            ))
            .id();
        let slab = world.spawn(TargetInsetLockLines::default()).id();
        let lines = |world: &mut World| {
            world.run_system_once(drive_lock_lines).unwrap();
            world
                .entity(slab)
                .get::<TargetInsetLockLines>()
                .unwrap()
                .0
                .clone()
                .expect("a travel lock shows lines")
        };
        let telemetry = |goal_entity| ManeuverTelemetry {
            goal: Vec3::ZERO,
            goal_entity,
            park_point: Vec3::ZERO,
            distance: 0.0,
            braking: false,
            closing_speed: 0.0,
            brake_accel: 0.0,
            flip_point: None,
            seconds_to_flip: None,
            eta: Some(42.0),
        };

        let quiet = lines(&mut world);
        assert_eq!(quiet.status, Some(LockStatusType::Station));
        assert_eq!(quiet.timer, None, "no GOTO, no ETA");

        world.entity_mut(player).insert(telemetry(Some(station)));
        assert_eq!(lines(&mut world).timer, Some(LockTimerType::Eta(42.0)));

        world.entity_mut(player).insert(telemetry(None));
        assert_eq!(
            lines(&mut world).timer,
            None,
            "a GOTO to a point is not this lock's arrival"
        );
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

    fn shown_lines(world: &mut World) -> Option<LockLines> {
        world
            .query::<&TargetInsetLockLines>()
            .single(world)
            .expect("one slab")
            .0
            .clone()
    }

    fn shown_name(world: &mut World) -> Option<String> {
        shown_lines(world).map(|lines| lines.name)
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
        let combat = shown_lines(app.world_mut()).expect("the combat lines");
        assert_eq!(
            (combat.slot, combat.name.as_str(), combat.range.as_str()),
            (InsetSlotType::Combat, "RAIDER", "500 m"),
            "the combat lock owns the slot over a framable travel target"
        );
        assert_eq!(combat.closing, None, "no target velocity, no closing speed");

        // Clearing the combat lock falls back to the travel target.
        app.world_mut().get_mut::<CombatLock>(player).unwrap().0 = None;
        app.update();
        assert_eq!(framed_target(app.world_mut()), Some(depot));
        let travel = shown_lines(app.world_mut()).expect("the travel lines");
        assert_eq!(
            (
                travel.slot,
                travel.name.as_str(),
                travel.range.as_str(),
                travel.closing.as_deref()
            ),
            (InsetSlotType::Travel, "DEPOT", "800 m", Some("+10.0 m/s")),
            "travel shows its range and a signed closing speed"
        );

        // A combat target that vanishes without destruction proof is stale:
        // the travel target shows, no kill cam runs, and no lock moves.
        app.world_mut().get_mut::<CombatLock>(player).unwrap().0 = Some(raider);
        app.update();
        assert_eq!(framed_target(app.world_mut()), Some(raider));
        app.world_mut().despawn(raider);
        app.update();
        assert_eq!(framed_target(app.world_mut()), Some(depot));
        assert_eq!(shown_name(app.world_mut()).as_deref(), Some("DEPOT"));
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

        // The same frame: the frozen final shot, no travel lines over it,
        // and the DESTROYED ribbon up.
        let panel = panel_entity(app.world_mut());
        assert!(app.world().get::<TargetInsetKillCam>(panel).is_some());
        assert_eq!(camera_pose(app.world_mut()), final_pose);
        assert_eq!(
            shown_lines(app.world_mut()),
            None,
            "no travel lines over the kill-cam image"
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
        assert_eq!(shown_name(app.world_mut()).as_deref(), Some("DEPOT"));
        assert_eq!(camera_count(app.world_mut()), 1);
        assert_eq!(
            app.world().get::<TravelLock>(player).unwrap().0,
            Some(depot),
            "the inset writes no lock"
        );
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
