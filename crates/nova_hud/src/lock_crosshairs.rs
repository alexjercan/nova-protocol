//! The two-lock crosshair language of the deliberate-radar model: show,
//! don't tell.
//!
//! - WHITE crosshair on the [`TravelLock`] target - the nav designation. The
//!   COMBAT crosshair (the existing reticle in hud/torpedo_target.rs, kept
//!   slightly SMALLER so the two overlap cleanly on one body) is always
//!   combat-RED: the on-object lock language is purely slot-colored - red
//!   bracket = combat lock, white bracket = travel lock; the relation tint
//!   and the reticle corner pips are retired, since a visible combat reticle
//!   already implies weapons-hot.
//! - A HOLLOW bordered box riding the live lock while a radar gesture is
//!   ENGAGED (past the hold threshold; nothing renders inside the tap
//!   window), colored by the engaged slot, with a DISTANCE-ONLY label
//!   identical for both slots: the name read as clutter and the slot
//!   asymmetry as a bug, so names live on the inset's faction line and the
//!   readout.
//! - An UNLATCH GHOST per tap-clear: the crosshair visibly pops off
//!   the target - scale up, fade out - in the slot's color; the staged
//!   double tap reads as two distinct pops. Replaces the old text toast
//!   (the LockOff cue in audio/ is its sound).
//! - A brief centered red flash when the radar is DENIED (no Lock
//!   capability; pairs with the deny buzz).
//! - The RADAR SIGHT: while the radar search runs (Ctrl held, either slot), a
//!   translucent white lock-on square at the screen centre, sized to the pick
//!   zone, so the player can see where to put a body. It closes in on press,
//!   breathes while held, and fades on release.
//!
//! The old "WEAPONS HOT ..." status text block is GONE: the inset frame
//! carries the safety state, the inset's presence is the guided-torpedo
//! signal, and "TORP: DUMB" died without replacement (the red reticle's
//! presence anywhere IS the guided cue).

use bevy::prelude::*;
use nova_events::units::prelude::*;
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;
use nova_ui::{
    theme::combat,
    widget::{metrics, UiText},
};

use crate::prelude::*;

/// The `lock_crosshairs_hud` spawner, the crosshair, ghost, candidate,
/// deny-flash and sight markers, and `LockCrosshairsHudPlugin`.
pub mod prelude {
    pub use super::{
        lock_crosshairs_hud, LockCrosshairsHudMarker, LockCrosshairsHudPlugin,
        LockUnlatchGhostMarker, RadarCandidateMarker, RadarDenyFlashMarker, RadarSightMarker,
        TravelCrosshairMarker,
    };
}

/// On-screen minimum size (px) of the white travel crosshair - a little
/// LARGER than the combat reticle (`MIN_RETICLE_PX` 32) so an overlapped pair
/// reads as two rings.
const TRAVEL_CROSSHAIR_MIN_PX: f32 = 40.0;

/// Apparent-size multiplier of the travel crosshair vs the combat reticle
/// (which tracks at 1.0): keeps an overlapped pair concentric at any target
/// size, not just at the min-px floor. A feel knob.
const TRAVEL_CROSSHAIR_SCALE: f32 = 1.35;

/// Side (px) of the lock bracket picture, and the arm of each of its corners.
const BRACKET_PICTURE_PX: f32 = 512.0;
const BRACKET_ARM_PX: f32 = 192.0;

/// The bracket's size (px) at which its corners stop growing: a lock on a
/// planet close by spans the window, and corners that kept growing drew bars
/// across it.
const BRACKET_CORNER_MAX_PX: f32 = 160.0;

/// Travel-lock white.
const TRAVEL_COLOR: Color = Color::srgba(1.0, 1.0, 1.0, 0.9);

/// Radar box size (px, fixed - the hollow cue is a searching aid, not a
/// range readout).
pub(crate) const RADAR_BOX_PX: f32 = 48.0;
/// The distance label's font size, in UI px.
const RADAR_LABEL_PX: f32 = 11.0;

/// Radar cue colors by engaged slot.
const RADAR_TRAVEL_COLOR: Color = Color::srgba(1.0, 1.0, 1.0, 0.7);
const RADAR_COMBAT_COLOR: Color = combat::at(combat::LOCK, 0.8);

/// Unlatch ghost: lifetime (s) and how far it grows (fraction of its start
/// size).
///
/// The start size is STAMPED from the crosshair the ghost stands in for at the
/// moment it lets go, not authored: the crosshairs track apparent size, so a
/// fixed start pops a 40 px stamp off a reticle that was 300 px across. The
/// per-slot constants below are the floors the crosshairs themselves carry -
/// what a ghost starts at when the crosshair never laid out (the target left
/// the screen in the same frame it was cleared).
const GHOST_SECONDS: f32 = 0.7;
const GHOST_GROWTH: f32 = 0.8;
const GHOST_TRAVEL_PX: f32 = TRAVEL_CROSSHAIR_MIN_PX;
const GHOST_COMBAT_PX: f32 = 32.0;

/// Radar-denied flash: a centered hollow box, red, gone fast.
const DENY_FLASH_SECONDS: f32 = 0.35;

/// Radar sight opacity. The owner asked for the lock-on square in white and
/// "a bit transparent": half the travel crosshair's 0.9, so a lock under the
/// sight still reads as the solid one of the two and the body inside stays
/// visible.
const SIGHT_ALPHA: f32 = 0.45;

/// Radar sight white. The theme has no white token: its semantic colours are
/// meaning-carrying hues, and the white crosshairs in this file are local
/// constants too.
const SIGHT_COLOR: Color = Color::srgba(1.0, 1.0, 1.0, SIGHT_ALPHA);

/// The sight opens from this multiple of its size and closes in onto the pick
/// zone, so the press reads as the sight focusing.
const SIGHT_OPEN_SCALE: f32 = 1.8;

/// Seconds the opening takes (cubic ease-out).
const SIGHT_OPEN_SECS: f32 = 0.18;

/// One full breath while held, seconds.
const SIGHT_BREATH_SECS: f32 = 1.6;

/// How far the sight grows at the top of a breath, as a fraction of its size.
/// Small, because the square is the pick zone and must not misstate it.
const SIGHT_BREATH_GROWTH: f32 = 0.06;

/// Seconds the sight takes to fade out after release.
const SIGHT_FADE_SECS: f32 = 0.12;

/// Marker for the crosshairs layer root.
#[derive(Component, Debug, Clone, Reflect)]
pub struct LockCrosshairsHudMarker;

/// The crosshair sprite the unlatch ghosts are stamped from, stored on the
/// layer root at setup so runtime spawns need no asset plumbing.
#[derive(Component, Debug, Clone, Reflect)]
pub struct LockGhostSprite(pub Handle<Image>);

/// Marker for the white travel crosshair node.
#[derive(Component, Debug, Clone, Reflect)]
pub struct TravelCrosshairMarker;

/// Marker for the hollow radar box (the radar-active adornment).
#[derive(Component, Debug, Clone, Reflect)]
pub struct RadarCandidateMarker;

/// The radar sight at the screen centre. Shown while the player's radar
/// search runs; the driver owns its size, scale, alpha and visibility.
#[derive(Component, Debug, Clone, Default, Reflect)]
pub struct RadarSightMarker {
    /// Seconds since the search opened; `None` while it is closed.
    pub held_secs: Option<f32>,
    /// Seconds of the release fade left.
    pub fade_secs: f32,
}

/// Marker for the radar box's travel-sweep label (name + distance).
#[derive(Component, Debug, Clone, Reflect)]
struct RadarCandidateLabelMarker;

/// One unlatch ghost: `age` drives the grow-and-fade pop.
#[derive(Component, Debug, Clone, Reflect)]
pub struct LockUnlatchGhostMarker {
    /// Seconds since the ghost spawned.
    pub age: f32,
    /// Which slot popped (drives color).
    pub combat: bool,
    /// On-screen size (px) the crosshair held at unlatch; the pop grows from
    /// exactly there, so the stamp starts where the player last saw the ring.
    pub start_px: f32,
}

/// The centered radar-denied flash node; `remaining` counts down its life
/// (zero or below = hidden).
#[derive(Component, Debug, Clone, Reflect)]
pub struct RadarDenyFlashMarker {
    /// Seconds of flash left.
    pub remaining: f32,
}

/// The lock bracket in `color`: four corners that grow with the node up to
/// [`BRACKET_CORNER_MAX_PX`] and then only move apart.
pub(crate) fn lock_bracket(sprite: Handle<Image>, color: Color) -> ImageNode {
    ImageNode::new(sprite)
        .with_color(color)
        .with_mode(NodeImageMode::Sliced(TextureSlicer {
            border: BorderRect::all(BRACKET_ARM_PX),
            max_corner_scale: BRACKET_CORNER_MAX_PX / BRACKET_PICTURE_PX,
            ..default()
        }))
}

/// The crosshairs layer: the radar sight, the travel crosshair + the radar box
/// (both screen-indicator nodes, hidden while their anchors are `None`) and the
/// deny flash. Unlatch ghosts are spawned into this layer at runtime.
pub fn lock_crosshairs_hud(target_sprite: Handle<Image>) -> impl Bundle {
    (
        Name::new("LockCrosshairsHUD"),
        LockCrosshairsHudMarker,
        LockGhostSprite(target_sprite.clone()),
        screen_indicator_layer(),
        children![
            // First child, so every lock mark draws over it.
            (
                Name::new("RadarSight"),
                RadarSightMarker::default(),
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Percent(50.0),
                    top: Val::Percent(50.0),
                    ..default()
                },
                UiTransform::default(),
                lock_bracket(target_sprite.clone(), SIGHT_COLOR),
                Visibility::Hidden,
            ),
            (
                Name::new("TravelCrosshair"),
                TravelCrosshairMarker,
                screen_indicator(ScreenIndicatorConfig {
                    anchor: None,
                    size: ScreenIndicatorSize::ApparentSize {
                        min_px: TRAVEL_CROSSHAIR_MIN_PX,
                        // Rendered a step LARGER than the combat reticle
                        // (scale 1.0) so an overlapped pair on a big/close
                        // body stays two concentric rings instead of two
                        // same-size sprites shimmering over each other.
                        scale: TRAVEL_CROSSHAIR_SCALE,
                    },
                    offset: Vec2::ZERO,
                    offscreen: ScreenIndicatorOffscreen::Hide,
                }),
                lock_bracket(target_sprite, TRAVEL_COLOR),
            ),
            (
                Name::new("RadarCandidate"),
                RadarCandidateMarker,
                screen_indicator(ScreenIndicatorConfig {
                    anchor: None,
                    size: ScreenIndicatorSize::Fixed(Vec2::splat(RADAR_BOX_PX)),
                    offset: Vec2::ZERO,
                    offscreen: ScreenIndicatorOffscreen::Hide,
                }),
                // Hollow: a border-only box around the solid committed
                // crosshair - "the radar is live and retargeting".
                BorderColor::all(RADAR_TRAVEL_COLOR),
                children![(
                    Name::new("RadarCandidateLabel"),
                    RadarCandidateLabelMarker,
                    Text::new(""),
                    TextFont::from_font_size(RADAR_LABEL_PX),
                    // Beside the box the label has no width to wrap in.
                    TextLayout {
                        linebreak: LineBreak::NoWrap,
                        ..default()
                    },
                    UiText,
                    TextColor(RADAR_TRAVEL_COLOR),
                    // Right of the box: the target's name chip stands above it
                    // and the verb cue below it. Half the default line height
                    // up from the middle centres the one line.
                    Node {
                        position_type: PositionType::Absolute,
                        top: Val::Percent(50.0),
                        left: Val::Percent(100.0),
                        margin: UiRect {
                            left: Val::Px(metrics::GAP_S),
                            top: Val::Px(-RADAR_LABEL_PX * 0.6),
                            ..default()
                        },
                        ..default()
                    },
                )],
            ),
            (
                Name::new("RadarDenyFlash"),
                RadarDenyFlashMarker { remaining: 0.0 },
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Percent(50.0),
                    top: Val::Percent(50.0),
                    width: Val::Px(RADAR_BOX_PX),
                    height: Val::Px(RADAR_BOX_PX),
                    margin: UiRect {
                        left: Val::Px(-RADAR_BOX_PX * 0.5),
                        top: Val::Px(-RADAR_BOX_PX * 0.5),
                        ..default()
                    },
                    border: UiRect::all(Val::Px(2.0)),
                    ..default()
                },
                BorderColor::all(RADAR_COMBAT_COLOR),
                Visibility::Hidden,
            ),
        ],
    )
}

/// The border box needs a real border width on its node; the widget owns
/// position/size, so patch the border in after spawn.
fn style_radar_box(mut q_box: Query<&mut Node, Added<RadarCandidateMarker>>) {
    for mut node in &mut q_box {
        node.border = UiRect::all(Val::Px(2.0));
    }
}

/// Drives the two-lock crosshair language: the white travel crosshair, the
/// hollow radar box, the radar sight, the per-tap unlatch ghosts, and the
/// radar-denied flash.
/// Registers the ghost/flash/sprite/sight types and adds `style_radar_box`,
/// `drive_travel_crosshair`, `drive_radar_candidate`, `drive_radar_sight`,
/// `spawn_unlatch_ghosts`, `fade_unlatch_ghosts` and `flash_radar_deny` in
/// Update within [`super::NovaHudSystems`].
#[derive(Default)]
pub struct LockCrosshairsHudPlugin;

impl Plugin for LockCrosshairsHudPlugin {
    fn build(&self, app: &mut App) {
        trace!("LockCrosshairsHudPlugin: build");
        app.register_type::<LockUnlatchGhostMarker>();
        app.register_type::<RadarDenyFlashMarker>();
        app.register_type::<LockGhostSprite>();
        app.register_type::<RadarSightMarker>();
        app.add_systems(
            Update,
            (
                style_radar_box,
                drive_travel_crosshair,
                drive_radar_candidate,
                drive_radar_sight,
                spawn_unlatch_ghosts,
                fade_unlatch_ghosts,
                flash_radar_deny,
            )
                .in_set(super::NovaHudSystems),
        );
    }
}

/// Point the white crosshair at the travel lock; `None` hides it via the
/// widget's anchor handling. It also hides while the player is docked to the
/// locked body: at that range it is as wide as the screen and covers the
/// message box and the keybind dock.
fn drive_travel_crosshair(
    q_player: Query<(&TravelLock, Option<&DockedShip>), With<PlayerSpaceshipMarker>>,
    q_connections: Query<&DockingConnection>,
    mut q_crosshair: Query<&mut ScreenIndicatorAnchor, With<TravelCrosshairMarker>>,
) {
    let lock = q_player.iter().next().and_then(|(lock, docked)| {
        let connection = docked.and_then(|docked| q_connections.get(docked.connection).ok());
        lock.0
            .filter(|target| !connection.is_some_and(|connection| connection.joins(*target)))
    });
    for mut anchor in &mut q_crosshair {
        **anchor = lock.map(ScreenIndicatorAnchorKind::Entity);
    }
}

/// The radar-active adornment: while a gesture is ENGAGED the hollow box
/// rides the LIVE LOCK - the engaged slot's current target - not the raw
/// candidate (keep-last means the candidate can be `None` over empty space
/// while the lock still holds; the adornment must not blink there). Inside
/// the tap window nothing renders. The label is DISTANCE ONLY and
/// identical for both slots: name + distance read as clutter, and
/// combat/travel behaving differently read as a bug; the target's name lives
/// on the inset viewfinder's faction line and the readout.
fn drive_radar_candidate(
    q_player: Query<
        (
            &GlobalTransform,
            Option<&RadarState>,
            &TravelLock,
            &CombatLock,
        ),
        With<PlayerSpaceshipMarker>,
    >,
    q_positions: Query<&GlobalTransform>,
    mut q_box: Query<
        (&mut ScreenIndicatorAnchor, &mut BorderColor, &Children),
        With<RadarCandidateMarker>,
    >,
    mut q_label: Query<(&mut Text, &mut TextColor), With<RadarCandidateLabelMarker>>,
) {
    let player = q_player.iter().next();
    let engaged = player
        .and_then(|(_, radar, ..)| radar.copied())
        .and_then(|radar| radar.engaged.map(|slot| (radar, slot)));
    for (mut anchor, mut border, children) in &mut q_box {
        let (target, color) = match (player, engaged) {
            (Some((_, _, travel, combat)), Some((radar, slot))) => {
                let slot_target = match slot {
                    RadarSlot::Travel => travel.0,
                    RadarSlot::Combat => combat.0,
                };
                (
                    radar.candidate.or(slot_target),
                    match slot {
                        RadarSlot::Combat => RADAR_COMBAT_COLOR,
                        RadarSlot::Travel => RADAR_TRAVEL_COLOR,
                    },
                )
            }
            _ => (None, RADAR_TRAVEL_COLOR),
        };
        **anchor = target.map(ScreenIndicatorAnchorKind::Entity);
        *border = BorderColor::all(color);
        let label = target
            .and_then(|target| {
                let ship = player.map(|(ship, ..)| ship)?;
                let position = q_positions.get(target).ok()?;
                Some(nova_ui::units::distance(Meters::from_engine(
                    ship.translation().distance(position.translation()),
                )))
            })
            .unwrap_or_default();
        for &child in children {
            if let Ok((mut text, mut label_color)) = q_label.get_mut(child) {
                if text.0 != label {
                    text.0 = label.clone();
                }
                label_color.0 = color;
            }
        }
    }
}

/// Side (logical px) of the radar sight on a viewport `viewport_height_px`
/// tall: the diameter of the pick circle. [`RADAR_PICK_TOLERANCE`] is a share
/// of the viewport HALF-height, so the radius is `tolerance * height / 2`.
fn sight_side_px(viewport_height_px: f32) -> f32 {
    RADAR_PICK_TOLERANCE * viewport_height_px
}

/// The sight's scale `held_secs` into the search: it closes in from
/// [`SIGHT_OPEN_SCALE`] to 1 over [`SIGHT_OPEN_SECS`] (cubic ease-out), then
/// breathes between 1 and `1 + SIGHT_BREATH_GROWTH`.
fn sight_scale(held_secs: f32) -> f32 {
    if held_secs < SIGHT_OPEN_SECS {
        let eased = 1.0 - (1.0 - held_secs / SIGHT_OPEN_SECS).powi(3);
        return SIGHT_OPEN_SCALE + (1.0 - SIGHT_OPEN_SCALE) * eased;
    }
    let phase = (held_secs - SIGHT_OPEN_SECS) / SIGHT_BREATH_SECS;
    1.0 + SIGHT_BREATH_GROWTH * 0.5 * (1.0 - (std::f32::consts::TAU * phase).cos())
}

/// Show the radar sight while the player's radar search runs: a
/// [`RadarState`] is on the ship (the Ctrl hold opened it) and there is a
/// player camera for the pick to read the screen centre from - the same two
/// facts `update_radar_search` needs. Pause, interface and cinematic hiding
/// come from the layer root's [`HudTier`] in `apply_hud_visibility`; the
/// sight writes `Inherited`, never `Visible`, so that hide reaches it.
///
/// Runs on the HUD's default clock like [`super::emphasis`]: the search only
/// opens in unpaused flight.
fn drive_radar_sight(
    time: Res<Time>,
    centre: ScreenCentreRay,
    q_player: Query<Has<RadarState>, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>,
    q_layer: Query<&ComputedNode, With<LockCrosshairsHudMarker>>,
    mut q_sight: Query<(
        &mut RadarSightMarker,
        &ChildOf,
        &mut Node,
        &mut UiTransform,
        &mut ImageNode,
        &mut Visibility,
    )>,
) {
    let searching = q_player.iter().any(|open| open) && centre.ray().is_some();
    let dt = time.delta_secs();
    for (mut sight, child_of, mut node, mut transform, mut image, mut visibility) in &mut q_sight {
        // The layer fills the UI viewport, so its height is the viewport's.
        let viewport_height = q_layer
            .get(child_of.parent())
            .map_or(0.0, |layer| layer.size().y * layer.inverse_scale_factor());
        let side = sight_side_px(viewport_height);
        if node.width != Val::Px(side) {
            node.width = Val::Px(side);
            node.height = Val::Px(side);
            node.margin = UiRect {
                left: Val::Px(-side * 0.5),
                top: Val::Px(-side * 0.5),
                ..default()
            };
        }

        let alpha = if searching {
            let held = sight.held_secs.map_or(0.0, |held| held + dt);
            sight.held_secs = Some(held);
            sight.fade_secs = SIGHT_FADE_SECS;
            transform.scale = Vec2::splat(sight_scale(held));
            SIGHT_ALPHA
        } else {
            sight.held_secs = None;
            sight.fade_secs = (sight.fade_secs - dt).max(0.0);
            SIGHT_ALPHA * sight.fade_secs / SIGHT_FADE_SECS
        };
        image.color = SIGHT_COLOR.with_alpha(alpha);
        visibility.set_if_neq(if alpha > 0.0 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

/// Spawn an unlatch ghost per tap-clear: a crosshair stamp on the
/// cleared target that grows and fades - the wordless "the lock let go".
/// The toast message always carries the target (the tap only fires on a
/// `Some` slot), so there is nothing to pop for a `None`.
fn spawn_unlatch_ghosts(
    mut commands: Commands,
    mut toasts: MessageReader<LockClearedToast>,
    q_layer: Query<(Entity, &LockGhostSprite), With<LockCrosshairsHudMarker>>,
    q_travel: Query<&ComputedNode, With<TravelCrosshairMarker>>,
    q_combat: Query<&ComputedNode, With<TorpedoTargetReticleMarker>>,
) {
    let Some((layer, sprite)) = q_layer.iter().next() else {
        // No player HUD: drain quietly.
        toasts.read().for_each(|_| {});
        return;
    };
    // The crosshair sizes this frame still hold the ring the player was
    // looking at: the widget re-sizes a node from its anchor, and the anchor
    // only goes away on the frame the clear is processed.
    let stamp = |computed: Option<&ComputedNode>, floor: f32| {
        computed
            .map(|computed| {
                let size = computed.size() * computed.inverse_scale_factor();
                size.x.max(size.y)
            })
            .filter(|px| *px > 0.0)
            .unwrap_or(floor)
    };
    for toast in toasts.read() {
        let Some(target) = toast.target else {
            continue;
        };
        let (color, start_px) = if toast.combat {
            (
                RADAR_COMBAT_COLOR,
                stamp(q_combat.iter().next(), GHOST_COMBAT_PX),
            )
        } else {
            (TRAVEL_COLOR, stamp(q_travel.iter().next(), GHOST_TRAVEL_PX))
        };
        commands.entity(layer).with_child((
            Name::new("LockUnlatchGhost"),
            LockUnlatchGhostMarker {
                age: 0.0,
                combat: toast.combat,
                start_px,
            },
            screen_indicator(ScreenIndicatorConfig {
                anchor: Some(ScreenIndicatorAnchorKind::Entity(target)),
                size: ScreenIndicatorSize::Fixed(Vec2::splat(start_px)),
                offset: Vec2::ZERO,
                offscreen: ScreenIndicatorOffscreen::Hide,
            }),
            lock_bracket(sprite.0.clone(), color),
        ));
    }
}

/// Grow and fade the unlatch ghosts, despawning them after
/// [`GHOST_SECONDS`]. The widget re-applies `ScreenIndicatorSize` to the
/// node every frame, so the growth mutates the size component, not the
/// node.
fn fade_unlatch_ghosts(
    time: Res<Time>,
    mut commands: Commands,
    mut q_ghosts: Query<(
        Entity,
        &mut LockUnlatchGhostMarker,
        &mut ScreenIndicatorSize,
        &mut ImageNode,
    )>,
) {
    for (ghost, mut marker, mut size, mut image) in &mut q_ghosts {
        marker.age += time.delta_secs();
        let t = marker.age / GHOST_SECONDS;
        if t >= 1.0 {
            commands.entity(ghost).despawn();
            continue;
        }
        *size = ScreenIndicatorSize::Fixed(Vec2::splat(marker.start_px * (1.0 + GHOST_GROWTH * t)));
        let base = if marker.combat {
            RADAR_COMBAT_COLOR
        } else {
            TRAVEL_COLOR
        };
        image.color = base.with_alpha(base.alpha() * (1.0 - t));
    }
}

/// Flash the centered deny box while [`RadarDenied`] burns down: the
/// visual half of the deny cue (the buzz is the audio module's).
fn flash_radar_deny(
    time: Res<Time>,
    mut denied: MessageReader<RadarDenied>,
    mut q_flash: Query<(&mut RadarDenyFlashMarker, &mut Visibility, &mut BorderColor)>,
) {
    let denied_now = denied.read().next().is_some();
    for (mut flash, mut visibility, mut border) in &mut q_flash {
        if denied_now {
            flash.remaining = DENY_FLASH_SECONDS;
        }
        if flash.remaining > 0.0 {
            flash.remaining -= time.delta_secs();
            let alpha = (flash.remaining / DENY_FLASH_SECONDS).clamp(0.0, 1.0);
            *border = BorderColor::all(RADAR_COMBAT_COLOR.with_alpha(alpha));
            visibility.set_if_neq(Visibility::Visible);
        } else {
            visibility.set_if_neq(Visibility::Hidden);
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;

    use super::{
        super::chip_layout_rig::{
            chip_layout_app, measure, measure_text_leaf, only_descendant_with, settle,
        },
        *,
    };

    #[test]
    fn travel_crosshair_follows_the_travel_lock() {
        let mut world = World::new();
        let player = world.spawn((PlayerSpaceshipMarker, TravelLock(None))).id();
        let crosshair = world
            .spawn((
                TravelCrosshairMarker,
                screen_indicator(ScreenIndicatorConfig::default()),
            ))
            .id();

        world.run_system_once(drive_travel_crosshair).unwrap();
        assert_eq!(
            **world
                .entity(crosshair)
                .get::<ScreenIndicatorAnchor>()
                .unwrap(),
            None
        );

        let target = world.spawn_empty().id();
        world.get_mut::<TravelLock>(player).unwrap().0 = Some(target);
        world.run_system_once(drive_travel_crosshair).unwrap();
        assert_eq!(
            **world
                .entity(crosshair)
                .get::<ScreenIndicatorAnchor>()
                .unwrap(),
            Some(ScreenIndicatorAnchorKind::Entity(target)),
            "the white crosshair rides the travel lock"
        );

        world.get_mut::<TravelLock>(player).unwrap().0 = None;
        world.run_system_once(drive_travel_crosshair).unwrap();
        assert_eq!(
            **world
                .entity(crosshair)
                .get::<ScreenIndicatorAnchor>()
                .unwrap(),
            None,
            "clearing the lock hides the crosshair"
        );
    }

    #[test]
    fn travel_crosshair_hides_only_on_the_body_the_player_is_docked_to() {
        let mut world = World::new();
        let partner = world.spawn_empty().id();
        let elsewhere = world.spawn_empty().id();
        let port = world.spawn_empty().id();
        let player = world
            .spawn((PlayerSpaceshipMarker, TravelLock(Some(partner))))
            .id();
        let connection = world
            .spawn(DockingConnection {
                first_ship: player,
                first_section: port,
                second_ship: partner,
                second_section: port,
                helm: DockedHelmType::Neutral,
                measurement_fault: false,
            })
            .id();
        world.entity_mut(player).insert(DockedShip {
            connection,
            helm: Quat::IDENTITY,
            drives: false,
        });
        let crosshair = world
            .spawn((
                TravelCrosshairMarker,
                screen_indicator(ScreenIndicatorConfig::default()),
            ))
            .id();
        let anchor = |world: &World| **world.get::<ScreenIndicatorAnchor>(crosshair).unwrap();

        world.run_system_once(drive_travel_crosshair).unwrap();
        assert_eq!(anchor(&world), None, "docked to the locked body");

        world.get_mut::<TravelLock>(player).unwrap().0 = Some(elsewhere);
        world.run_system_once(drive_travel_crosshair).unwrap();
        assert_eq!(
            anchor(&world),
            Some(ScreenIndicatorAnchorKind::Entity(elsewhere)),
            "a lock on another body keeps its crosshair"
        );
    }

    /// A world with a player (at the origin), the radar box + label, and one
    /// named target 100 world units - 1 km - ahead. Returns (world, player,
    /// target, box, label).
    fn box_world() -> (World, Entity, Entity, Entity, Entity) {
        let mut world = World::new();
        let target = world
            .spawn((
                Name::new("SCAVENGER"),
                GlobalTransform::from_translation(Vec3::new(0.0, 0.0, -100.0)),
            ))
            .id();
        let player = world
            .spawn((
                PlayerSpaceshipMarker,
                GlobalTransform::IDENTITY,
                TravelLock(None),
                CombatLock(None),
            ))
            .id();
        let label = world
            .spawn((
                RadarCandidateLabelMarker,
                Text::new(""),
                TextColor(TRAVEL_COLOR),
            ))
            .id();
        let boxed = world
            .spawn((
                RadarCandidateMarker,
                screen_indicator(ScreenIndicatorConfig::default()),
                BorderColor::all(RADAR_TRAVEL_COLOR),
            ))
            .id();
        world.entity_mut(boxed).add_child(label);
        (world, player, target, boxed, label)
    }

    /// The distance stands right of the box, in one line at its middle, so the
    /// name chip above the box and the verb cue below it stay readable.
    #[test]
    fn the_radar_distance_stands_beside_the_box() {
        let mut app = chip_layout_app();
        let layer = app
            .world_mut()
            .spawn(lock_crosshairs_hud(Handle::default()))
            .id();
        let boxed = only_descendant_with::<RadarCandidateMarker>(&mut app, layer);
        let label = only_descendant_with::<RadarCandidateLabelMarker>(&mut app, layer);
        let mut node = app.world_mut().get_mut::<Node>(boxed).unwrap();
        (node.left, node.top) = (Val::Px(400.0), Val::Px(300.0));
        (node.width, node.height) = (Val::Px(RADAR_BOX_PX), Val::Px(RADAR_BOX_PX));
        app.world_mut().get_mut::<Text>(label).unwrap().0 = "8.02 km".into();
        settle(&mut app);

        let line = measure_text_leaf(&mut app, "8.02 km", RADAR_LABEL_PX);
        let (boxed, label) = (measure(&app, boxed), measure(&app, label));
        assert!(
            label.rect.min.x >= boxed.rect.max.x,
            "the label {:?} covers the box {:?}",
            label.rect,
            boxed.rect
        );
        assert!(
            (label.rect.center().y - boxed.rect.center().y).abs() <= 1.0,
            "the label {:?} is off the middle of the box {:?}",
            label.rect,
            boxed.rect
        );
        assert!(
            (label.size.y - line.y).abs() <= 0.5,
            "the label {:?} wraps",
            label.size
        );
    }

    fn box_anchor(world: &World, boxed: Entity) -> Option<ScreenIndicatorAnchorKind> {
        **world.entity(boxed).get::<ScreenIndicatorAnchor>().unwrap()
    }

    #[test]
    fn radar_box_rides_the_live_lock_with_a_distance_only_label() {
        let (mut world, player, target, boxed, label) = box_world();

        // Open search inside the tap window: nothing renders.
        world.entity_mut(player).insert(RadarState {
            engaged: None,
            candidate: Some(target),
            acquired: false,
            ..default()
        });
        world.run_system_once(drive_radar_candidate).unwrap();
        assert_eq!(
            box_anchor(&world, boxed),
            None,
            "inside the tap window nothing renders (F11)"
        );

        // Engaged travel sweep: the box rides the pick, white, and the
        // label is DISTANCE ONLY - the name read as clutter, and it lives on
        // the inset's faction line now.
        world.get_mut::<RadarState>(player).unwrap().engaged = Some(RadarSlot::Travel);
        world.get_mut::<TravelLock>(player).unwrap().0 = Some(target);
        world.run_system_once(drive_radar_candidate).unwrap();
        assert_eq!(
            box_anchor(&world, boxed),
            Some(ScreenIndicatorAnchorKind::Entity(target))
        );
        assert_eq!(
            world.entity(label).get::<Text>().unwrap().0,
            "1.00 km",
            "the sweep label is distance only (100 u = 1000 m -> 1.00 km)"
        );

        // Keep-last: the candidate drops over empty space but the lock
        // holds - the adornment must ride the lock, not blink.
        world.get_mut::<RadarState>(player).unwrap().candidate = None;
        world.run_system_once(drive_radar_candidate).unwrap();
        assert_eq!(
            box_anchor(&world, boxed),
            Some(ScreenIndicatorAnchorKind::Entity(target)),
            "keep-last: the adornment rides the held lock over empty space"
        );

        // A combat sweep goes red with the SAME distance-only label - the
        // slots no longer differ (the old asymmetry read as a bug).
        world.get_mut::<RadarState>(player).unwrap().engaged = Some(RadarSlot::Combat);
        world.get_mut::<RadarState>(player).unwrap().candidate = Some(target);
        world.get_mut::<CombatLock>(player).unwrap().0 = Some(target);
        world.run_system_once(drive_radar_candidate).unwrap();
        assert_eq!(
            *world.entity(boxed).get::<BorderColor>().unwrap(),
            BorderColor::all(RADAR_COMBAT_COLOR)
        );
        assert_eq!(
            world.entity(label).get::<Text>().unwrap().0,
            "1.00 km",
            "combat sweeps carry the same distance-only label"
        );

        // Search closed: the box hides.
        world.entity_mut(player).remove::<RadarState>();
        world.run_system_once(drive_radar_candidate).unwrap();
        assert_eq!(box_anchor(&world, boxed), None);
    }

    /// The pop starts where the ring the player was looking at actually was.
    /// The crosshairs track apparent size, so a fixed 32 px stamp off a 300 px
    /// reticle on a close carrier reads as a different object appearing, not
    /// as the lock letting go.
    #[test]
    fn an_unlatch_ghost_stamps_the_live_crosshair_size() {
        let start_px = |reticle_px: Option<f32>| -> f32 {
            let mut world = World::new();
            world.init_resource::<Messages<LockClearedToast>>();
            world.insert_resource(Time::<()>::default());
            let target = world.spawn_empty().id();
            world.spawn((LockCrosshairsHudMarker, LockGhostSprite(Handle::default())));
            if let Some(px) = reticle_px {
                world.spawn((
                    TorpedoTargetReticleMarker,
                    ComputedNode {
                        size: Vec2::splat(px),
                        ..ComputedNode::DEFAULT
                    },
                ));
            }
            world
                .resource_mut::<Messages<LockClearedToast>>()
                .write(LockClearedToast {
                    combat: true,
                    target: Some(target),
                });
            world.run_system_once(spawn_unlatch_ghosts).unwrap();
            let mut q = world.query::<&LockUnlatchGhostMarker>();
            q.iter(&world).next().expect("a ghost spawned").start_px
        };

        assert_eq!(start_px(Some(300.0)), 300.0);
        // A crosshair that never laid out (the target left the screen on the
        // same frame) keeps the slot's own floor.
        assert_eq!(start_px(None), GHOST_COMBAT_PX);
    }

    #[test]
    fn unlatch_ghosts_pop_grow_and_expire() {
        let mut world = World::new();
        world.init_resource::<Messages<LockClearedToast>>();
        world.insert_resource(Time::<()>::default());
        let target = world.spawn_empty().id();
        world.spawn((LockCrosshairsHudMarker, LockGhostSprite(Handle::default())));

        world
            .resource_mut::<Messages<LockClearedToast>>()
            .write(LockClearedToast {
                combat: true,
                target: Some(target),
            });
        world.run_system_once(spawn_unlatch_ghosts).unwrap();

        let (ghost, anchor, size) = {
            let mut q = world.query::<(
                Entity,
                &ScreenIndicatorAnchor,
                &ScreenIndicatorSize,
                &LockUnlatchGhostMarker,
            )>();
            let (ghost, anchor, size, marker) = q.iter(&world).next().expect("a ghost spawned");
            assert!(marker.combat);
            (ghost, **anchor, *size)
        };
        assert_eq!(
            anchor,
            Some(ScreenIndicatorAnchorKind::Entity(target)),
            "the ghost pops where the crosshair was"
        );
        assert_eq!(
            size,
            ScreenIndicatorSize::Fixed(Vec2::splat(GHOST_COMBAT_PX)),
            "the ghost starts at the combat reticle size"
        );

        // Age it past its life: it despawns (the growth in between is the
        // same code path; the terminal state is the contract).
        world.get_mut::<LockUnlatchGhostMarker>(ghost).unwrap().age = GHOST_SECONDS + 0.01;
        world.run_system_once(fade_unlatch_ghosts).unwrap();
        assert!(
            world.get_entity(ghost).is_err(),
            "an expired ghost despawns"
        );
    }

    /// The sight is the pick zone, shown only while the radar search runs:
    /// hidden before the hold, the pick circle's diameter at two viewport
    /// heights while held, and gone once the release fade ends.
    #[test]
    fn the_radar_sight_shows_the_pick_zone_only_while_the_search_runs() {
        let mut world = World::new();
        world.insert_resource(Time::<()>::default());
        world.spawn((
            SpaceshipCameraController,
            Projection::Perspective(PerspectiveProjection::default()),
            GlobalTransform::IDENTITY,
        ));
        let player = world
            .spawn((SpaceshipRootMarker, PlayerSpaceshipMarker))
            .id();
        let viewport = |height: f32| ComputedNode {
            size: Vec2::new(height * 16.0 / 9.0, height),
            ..ComputedNode::DEFAULT
        };
        let layer = world
            .spawn((LockCrosshairsHudMarker, viewport(1080.0)))
            .id();
        let sight = world
            .spawn((
                RadarSightMarker::default(),
                Node::default(),
                UiTransform::default(),
                ImageNode::default(),
                Visibility::Hidden,
            ))
            .id();
        world.entity_mut(layer).add_child(sight);
        let system = world.register_system(drive_radar_sight);
        let visibility = |world: &World| *world.entity(sight).get::<Visibility>().unwrap();
        let width = |world: &World| world.entity(sight).get::<Node>().unwrap().width;

        world.run_system(system).unwrap();
        assert_eq!(visibility(&world), Visibility::Hidden, "no hold, no sight");

        world.entity_mut(player).insert(RadarState::default());
        world.run_system(system).unwrap();
        assert_eq!(
            visibility(&world),
            Visibility::Inherited,
            "the hold shows the sight"
        );
        assert_eq!(
            width(&world),
            Val::Px(RADAR_PICK_TOLERANCE * 1080.0),
            "at 1080 px the square spans the pick circle"
        );

        world.entity_mut(layer).insert(viewport(720.0));
        world.run_system(system).unwrap();
        assert_eq!(
            width(&world),
            Val::Px(RADAR_PICK_TOLERANCE * 720.0),
            "the square follows the viewport height"
        );

        world.entity_mut(player).remove::<RadarState>();
        world
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(SIGHT_FADE_SECS + 0.01));
        world.run_system(system).unwrap();
        assert_eq!(
            visibility(&world),
            Visibility::Hidden,
            "the release fades the sight out"
        );
    }

    #[test]
    fn the_deny_flash_lights_and_burns_down() {
        let mut world = World::new();
        world.init_resource::<Messages<RadarDenied>>();
        world.insert_resource(Time::<()>::default());
        let flash = world
            .spawn((
                RadarDenyFlashMarker { remaining: 0.0 },
                Visibility::Hidden,
                BorderColor::all(RADAR_COMBAT_COLOR),
            ))
            .id();
        // Registered ONCE so the MessageReader cursor persists across runs
        // (run_system_once rebuilds the system and would re-read the same
        // message - the registered-system lesson, LESSONS.md).
        let system = world.register_system(flash_radar_deny);

        world
            .resource_mut::<Messages<RadarDenied>>()
            .write(RadarDenied);
        world.run_system(system).unwrap();
        assert_eq!(
            *world.entity(flash).get::<Visibility>().unwrap(),
            Visibility::Visible,
            "a denied hold flashes the box"
        );

        // Burn it down: with the message consumed and the timer forced out,
        // the flash hides again (delivery guard above proves it lit).
        world
            .get_mut::<RadarDenyFlashMarker>(flash)
            .unwrap()
            .remaining = -1.0;
        world.run_system(system).unwrap();
        assert_eq!(
            *world.entity(flash).get::<Visibility>().unwrap(),
            Visibility::Hidden
        );
    }
}
