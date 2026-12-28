//! A reusable "world anchor -> UI node" indicator widget for the HUD.
//!
//! [`screen_indicator`] spawns an absolutely-positioned UI node that
//! [`ScreenIndicatorPlugin`] moves to its anchor's viewport projection every
//! frame: give it an entity to follow or a bare world point, and the widget
//! owns projection, visibility lifecycle, sizing, and off-screen policy, so
//! each HUD overlay is a thin consumer instead of a fresh copy of that loop.
//!
//! The indicator IS the projected node: parent it under a full-screen
//! [`screen_indicator_layer`] and attach arbitrary content to it - an
//! [`ImageNode`] sprite on the node itself, [`Text`] or bar children. The
//! widget only writes the node's position, size and visibility. Neither
//! bundle carries a [`Name`], so consumers name their own nodes.
//!
//! Deliberately UI-pass: not a second Camera2d (a second window-targeting
//! camera on Bevy 0.19 blacks out the 3D scene camera) and not gizmos
//! (debug-grade, no image/text styling). Projection uses the camera tagged
//! [`ScreenIndicatorCamera`].

use std::time::Duration;

use avian3d::prelude::*;
use bevy::{
    ecs::{entity::EntityHashMap, system::SystemParam},
    prelude::*,
    ui::UiSystems,
};
use nova_events::prelude::EntityId;
use nova_gameplay::prelude::subtree_bounding_sphere;
use nova_ship::prelude::{BodyRadius, CameraAuthoritySystems};
use nova_ui::widget::metrics;

use crate::{
    hud_keep_out::{HudKeepOuts, KeepOut, KeepOutExitType},
    keybind_dock::{dock_top_px, LaidOutDock},
    target_inset::TargetInsetHudMarker,
};

/// The screen-indicator spawners, its anchor, offset, size and offscreen components, and
/// `ScreenIndicatorPlugin` with `ScreenIndicatorSystems`.
pub mod prelude {
    pub use super::{
        screen_indicator, screen_indicator_layer, screen_indicator_node, ScreenIndicatorAnchor,
        ScreenIndicatorAnchorInView, ScreenIndicatorAnchorKind, ScreenIndicatorArrowMarker,
        ScreenIndicatorCamera, ScreenIndicatorClearance, ScreenIndicatorConfig,
        ScreenIndicatorMarker, ScreenIndicatorOffscreen, ScreenIndicatorOffset,
        ScreenIndicatorPlugin, ScreenIndicatorSize, ScreenIndicatorSystems,
        ScreenIndicatorYieldedMarker, ScreenLabelType,
    };
}

/// Marker for a screen-projected indicator node.
#[derive(Component, Debug, Clone, Reflect)]
pub struct ScreenIndicatorMarker;

/// What an indicator tracks in the world.
#[derive(Debug, Clone, Copy, PartialEq, Reflect)]
pub enum ScreenIndicatorAnchorKind {
    /// Follow this entity's `GlobalTransform`. The indicator hides when the
    /// entity no longer resolves (despawned, or not yet spawned).
    Entity(Entity),
    /// Project this fixed world point. Driver systems overwrite it each frame
    /// for computed anchors (e.g. an autopilot GOTO point).
    Point(Vec3),
}

/// The indicator's current anchor; `None` hides the indicator. Retargeting is
/// just writing this component.
#[derive(Component, Debug, Clone, Copy, PartialEq, Deref, DerefMut, Reflect)]
pub struct ScreenIndicatorAnchor(pub Option<ScreenIndicatorAnchorKind>);

/// Whether the anchor itself projects inside the view, before any offset,
/// clearance or edge clamp. An optional component: the widget writes it each
/// frame the anchor resolves.
///
/// A consumer that changes its look while its target is in view keys on this,
/// not on the edge clamp. The clamp tests the OFFSET point, so a look that
/// changes the offset would move its own clamp and flip back and forth on a
/// target near the edge.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq, Deref, Reflect)]
pub struct ScreenIndicatorAnchorInView(pub bool);

/// Marker for an indicator another HUD element stands in for: the widget
/// hides it and its arrows and leaves it out of the label fit, so it claims
/// no room. Its owner adds and removes it before [`ScreenIndicatorSystems`].
#[derive(Component, Debug, Clone, Reflect)]
pub struct ScreenIndicatorYieldedMarker;

/// How the indicator node is sized each frame.
#[derive(Component, Debug, Clone, Copy, PartialEq, Reflect)]
pub enum ScreenIndicatorSize {
    /// A fixed on-screen size in logical pixels.
    Fixed(Vec2),
    /// Hug the node's own laid-out content: the indicator writes only its
    /// POSITION and leaves `width`/`height` to UI layout, centring on the size
    /// bevy_ui computed for it. This is what a text chip needs - a fixed box
    /// would either clip a long readout or pad a short one into a slab.
    ///
    /// Centring uses LAST frame's computed size (UI layout runs after this
    /// system), so a chip whose text just changed length is centred one frame
    /// late. That is invisible at readout cadence and is the price of hugging.
    Content,
    /// Track the anchor entity's on-screen extent (from the union of the
    /// NON-SENSOR collider AABBs of its subtree - trigger volumes are
    /// invisible and do not count as apparent size), never shrinking
    /// below `min_px`. `Point` anchors and entities without qualifying
    /// collider AABBs (e.g. a sensor-only beacon) fall back to `min_px`.
    ApparentSize {
        /// Minimum indicator size (px), also the fallback size.
        min_px: f32,
        /// Multiplier on the tracked extent: two
        /// indicators of the same anchor at scale 1.0 converge to the SAME
        /// pixel size on big/close targets and shimmer over each other; a
        /// distinct scale keeps them concentric rings. Applied to the
        /// apparent extent only - `min_px` stays the absolute floor.
        scale: f32,
    },
}

/// Offset (px) applied to the projected anchor point before the off-screen
/// test, so content can sit beside its anchor. Ignored while the anchor is
/// behind the camera (a clamped indicator hugs the edge regardless).
#[derive(Component, Debug, Clone, Copy, PartialEq, Deref, DerefMut, Reflect)]
pub struct ScreenIndicatorOffset(pub Vec2);

/// Stand the indicator clear of its anchor's own on-screen extent, instead of
/// at a fixed pixel offset from its centre.
///
/// A fixed offset is a promise about how big the thing underneath looks: the
/// 40 px that floats a marker above a cutter puts it amidships on a carrier and
/// on the mesh of a planetoid. This pushes the widget to the anchor's projected
/// EDGE plus a visual gap plus the widget's own reach along the push, so the
/// composition follows whatever the anchor currently looks like.
///
/// The extent is what the player SEES of the anchor: the union of its
/// subtree's non-sensor collider AABBs, or its [`BodyRadius`] when it has no
/// visible collider at all - a nav beacon's only collider is its trigger
/// sphere, and clearing THAT would park the chip kilometres off the orb.
///
/// Composes with [`ScreenIndicatorOffset`], which is still added on top: the
/// clearance owns the push away from the anchor, the offset owns any fixed
/// nudge the widget wants on top of it.
#[derive(Component, Debug, Clone, Copy, PartialEq, Reflect)]
pub struct ScreenIndicatorClearance {
    /// Screen-space direction to push along (y down); normalized on use. A
    /// zero direction disables the clearance.
    pub direction: Vec2,
    /// Gap (px) between the anchor's projected edge and the widget's near
    /// edge - the visual breathing room, calibrated so a small target at
    /// normal range keeps the composition the fixed offset gave it.
    pub gap_px: f32,
    /// Floor (px) on the total push. A distant or unmeasured anchor projects
    /// to almost nothing, and a widget sitting on its dot reads as a lock
    /// marker rather than as a label; this is the composition it keeps.
    pub min_px: f32,
}

/// What happens when the anchor projects outside the viewport (or is behind
/// the camera).
#[derive(Component, Debug, Clone, Copy, PartialEq, Reflect)]
pub enum ScreenIndicatorOffscreen {
    /// Hide the indicator until the anchor is back on-screen.
    Hide,
    /// Keep the indicator visible, clamped to the viewport edge inset by
    /// `margin_px`. A descendant tagged [`ScreenIndicatorArrowMarker`] is
    /// shown and rotated to point toward the anchor while clamped, and hidden
    /// while the anchor is on-screen.
    ///
    /// A [`ScreenLabelType`] indicator then slides along the edge past any
    /// fixed HUD panel it would cover, and stands over the bottom-centre
    /// key row across the whole width; the
    /// arrow keeps pointing at the anchor.
    ClampToEdge {
        /// Inset (px) from the viewport edges the indicator is clamped to.
        margin_px: f32,
    },
    /// Hide the indicator only while the anchor itself is out of view. A
    /// clearance that carries the box out of view while its anchor is in view,
    /// such as the edge of a planet that fills the screen, holds the whole box
    /// inside the view and over the key row instead.
    HideWithAnchor {
        /// Inset (px) of the held box from the viewport edge.
        margin_px: f32,
    },
}

/// A floating label: an indicator that never draws over a fixed HUD panel
/// ([`HudKeepOutPanel`](crate::hud_keep_out::HudKeepOutPanel)) nor over a label
/// of an earlier type.
///
/// Labels are fitted in declaration order, ties in screen order (top, then
/// left, then size, then the anchor's durable id and world point, never the
/// entity): each label moves the
/// shortest way clear of the panels and of every label fitted before it, so a
/// later label gives way and an earlier one holds. A label moved on screen
/// shows no arrow: the arrow marks the edge clamp alone. Graphics that
/// frame their anchor (reticles, rings, ship markers) carry no label type and
/// never move.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Reflect)]
pub enum ScreenLabelType {
    /// The speed chip beside the player's ship. Its owner fits it as one box
    /// with its RCS meter, so it holds and others give way.
    ShipReadout,
    /// A keycap cue (GOTO, ORBIT): the next input the player can press.
    InputCue,
    /// An objective marker chip.
    Objective,
    /// The chart waypoint chip.
    Waypoint,
    /// A maneuver readout: the destination ETA, the flip mark, the orbit radius.
    Maneuver,
    /// A beacon chip.
    Beacon,
    /// An edge pointer with its distance. Only takes part while pinned: on
    /// screen it draws nothing.
    EdgePointer,
    /// A cargo canister chip.
    Canister,
}

/// The least clearance (UI px) between a floating label and a fixed panel or
/// another label.
pub(crate) const LABEL_GAP_PX: f32 = metrics::GAP;

/// Marker for the optional direction-arrow node under a clamping indicator.
/// The arrow art is expected to point up; the widget rotates it via
/// [`UiTransform`].
#[derive(Component, Debug, Clone, Reflect)]
pub struct ScreenIndicatorArrowMarker;

/// Marker for the camera indicators project through. Exactly one camera
/// should carry it: without one every indicator hides, and with more than
/// one the first is used and a warning is logged once.
#[derive(Component, Debug, Clone, Reflect)]
pub struct ScreenIndicatorCamera;

/// Configuration for [`screen_indicator`].
#[derive(Clone, Debug)]
pub struct ScreenIndicatorConfig {
    /// Initial anchor; usually `None` until a driver system sets one.
    pub anchor: Option<ScreenIndicatorAnchorKind>,
    /// Sizing mode.
    pub size: ScreenIndicatorSize,
    /// Pixel offset from the projected anchor point.
    pub offset: Vec2,
    /// Off-screen policy.
    pub offscreen: ScreenIndicatorOffscreen,
}

impl Default for ScreenIndicatorConfig {
    fn default() -> Self {
        Self {
            anchor: None,
            size: ScreenIndicatorSize::Fixed(Vec2::splat(24.0)),
            offset: Vec2::ZERO,
            offscreen: ScreenIndicatorOffscreen::Hide,
        }
    }
}

/// Bundle for one screen-projected indicator: the absolutely-positioned node
/// [`ScreenIndicatorPlugin`] drives. Starts hidden; parent it under a
/// [`screen_indicator_layer`] and attach content (sprite, text, arrow).
pub fn screen_indicator(config: ScreenIndicatorConfig) -> impl Bundle {
    trace!("screen_indicator: config {:?}", config);

    (
        ScreenIndicatorMarker,
        ScreenIndicatorAnchor(config.anchor),
        config.size,
        ScreenIndicatorOffset(config.offset),
        config.offscreen,
        Node {
            position_type: PositionType::Absolute,
            ..default()
        },
        Pickable::IGNORE,
        Visibility::Hidden,
    )
}

/// Like [`screen_indicator`], but for an indicator that is ALSO a styled box
/// (a chip with a border, padding and children). Bevy refuses a bundle with two
/// `Node`s, so a caller that needs its own layout cannot simply add one next to
/// [`screen_indicator`]'s - it hands its node here instead and the projection
/// fields are stamped onto it.
pub fn screen_indicator_node(config: ScreenIndicatorConfig, mut node: Node) -> impl Bundle {
    trace!("screen_indicator_node: config {:?}", config);

    node.position_type = PositionType::Absolute;
    (
        ScreenIndicatorMarker,
        ScreenIndicatorAnchor(config.anchor),
        config.size,
        ScreenIndicatorOffset(config.offset),
        config.offscreen,
        node,
        Pickable::IGNORE,
        Visibility::Hidden,
    )
}

/// Bundle for a full-screen click-through container to parent indicators
/// under, so consumers stop copy-pasting the layer node.
pub fn screen_indicator_layer() -> impl Bundle {
    (
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            ..default()
        },
        Pickable::IGNORE,
    )
}

/// System set for the indicator update, so consumers can order driver systems
/// before it. Lives in PostUpdate, between the chase camera's final move and
/// UI layout; Update-schedule drivers precede it by schedule order.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct ScreenIndicatorSystems;

/// Plugin that projects every [`ScreenIndicatorMarker`] node to its anchor
/// each frame.
#[derive(Default)]
pub struct ScreenIndicatorPlugin;

impl Plugin for ScreenIndicatorPlugin {
    fn build(&self, app: &mut App) {
        trace!("ScreenIndicatorPlugin: build");

        // Projection must sample the SAME camera pose the frame renders
        // with. In Update the chase camera has not moved yet (the rig moves it
        // in PostUpdate), so indicators lagged the world by one frame of
        // camera motion - a visible HUD twitch. The slot is: after the LAST
        // camera writer, before UI layout consumes the node positions (bevy_ui
        // runs layout BEFORE transform propagation, so fresh poses are computed
        // via TransformHelper inside the system rather than read from
        // GlobalTransform).
        //
        // The last writer is `Override`, not the chase rig: a scripted pose - a
        // cinematic, photo mode, a capture script - overwrites the solved pose
        // afterwards, and indicators ordered against the rig alone projected
        // every one of those frames through a camera that was not the one
        // rendering them.
        app.configure_sets(
            PostUpdate,
            ScreenIndicatorSystems
                .after(CameraAuthoritySystems::Override)
                .before(UiSystems::Layout),
        );
        app.add_systems(
            PostUpdate,
            update_screen_indicators.in_set(ScreenIndicatorSystems),
        );
    }
}

/// Where an indicator ends up this frame.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Placement {
    /// Not drawn this frame.
    Hidden,
    /// Drawn centered at `center` (viewport px). `arrow` is the direction
    /// toward the anchor when the indicator is clamped to the edge, `None`
    /// while the anchor is on-screen.
    Visible { center: Vec2, arrow: Option<Vec2> },
}

/// Decide visibility and position from the projected anchor.
///
/// `projected` is the viewport projection of the (offset) anchor point, or
/// `None` when the anchor does not project (behind the camera); `view_pos` is
/// the anchor in camera space, used to keep a direction in that case.
/// `anchor_in_view` is whether the anchor projects in view without its offset.
fn place(
    viewport: Vec2,
    projected: Option<Vec2>,
    anchor_in_view: bool,
    view_pos: Vec3,
    policy: ScreenIndicatorOffscreen,
) -> Placement {
    let center = viewport / 2.0;
    match projected {
        Some(pos) if in_view(pos, viewport) => Placement::Visible {
            center: pos,
            arrow: None,
        },
        Some(pos) => match policy {
            ScreenIndicatorOffscreen::Hide => Placement::Hidden,
            ScreenIndicatorOffscreen::HideWithAnchor { margin_px } if anchor_in_view => {
                Placement::Visible {
                    center: clamp_to_rect(pos, viewport, margin_px),
                    arrow: None,
                }
            }
            ScreenIndicatorOffscreen::HideWithAnchor { .. } => Placement::Hidden,
            ScreenIndicatorOffscreen::ClampToEdge { margin_px } => {
                let dir = direction_from_center(pos, center);
                Placement::Visible {
                    center: clamp_to_rect(pos, viewport, margin_px),
                    arrow: Some(dir),
                }
            }
        },
        None => match policy {
            ScreenIndicatorOffscreen::Hide | ScreenIndicatorOffscreen::HideWithAnchor { .. } => {
                Placement::Hidden
            }
            ScreenIndicatorOffscreen::ClampToEdge { margin_px } => {
                let dir = behind_camera_direction(view_pos);
                // A virtual point far along the direction, clamped back to
                // the edge rect, lands the indicator on the correct edge.
                let pos = center + dir * viewport.max_element();
                Placement::Visible {
                    center: clamp_to_rect(pos, viewport, margin_px),
                    arrow: Some(dir),
                }
            }
        },
    }
}

/// Whether the viewport point `pos` lies inside a `viewport` of that size,
/// edges included.
fn in_view(pos: Vec2, viewport: Vec2) -> bool {
    pos.x >= 0.0 && pos.y >= 0.0 && pos.x <= viewport.x && pos.y <= viewport.y
}

/// Clamp `pos` to the viewport rect inset by `margin_px` (a negative margin is
/// zero). The indicator never leaves the viewport, and an inset wider than half
/// the viewport degenerates to the viewport center instead of panicking.
fn clamp_to_rect(pos: Vec2, viewport: Vec2, margin_px: f32) -> Vec2 {
    let margin = Vec2::splat(margin_px.max(0.0));
    let min = margin.min(viewport / 2.0);
    let max = (viewport - margin).max(viewport / 2.0);
    pos.clamp(min, max)
}

/// Clamp the center of a box of `size` so the WHOLE box stays inside the
/// viewport inset by `margin_px`. [`clamp_to_rect`] keeps only the center
/// inside, which is right for a point and wrong for anything as wide as a
/// labelled chip. Degenerate cases (a box or inset wider than the viewport)
/// collapse to the viewport center rather than panicking.
fn clamp_box_to_rect(center: Vec2, size: Vec2, viewport: Vec2, margin_px: f32) -> Vec2 {
    let margin = Vec2::splat(margin_px.max(0.0));
    let half = size.max(Vec2::ZERO) / 2.0;
    let min = (margin + half).min(viewport / 2.0);
    let max = (viewport - margin - half).max(viewport / 2.0);
    center.clamp(min, max)
}

/// The shift (px) that holds `min..max` inside `room_min..room_max`. An extent
/// wider than the room centres on it, like [`clamp_box_to_rect`].
fn hold_extent(min: f32, max: f32, room_min: f32, room_max: f32) -> f32 {
    if max - min > room_max - room_min {
        (room_min + room_max) / 2.0 - (min + max) / 2.0
    } else if min < room_min {
        room_min - min
    } else if max > room_max {
        room_max - max
    } else {
        0.0
    }
}

/// Where a `desired` box must move (UI px) to stay whole inside a `view` inset
/// by `margin_px` on both axes AND clear of every `keep_outs` rect grown by
/// `gap_px`. Returns the displacement to add to `desired`; zero when it
/// already fits.
///
/// The view wins: a box that cannot clear the keep-outs without leaving the
/// margin stays where the view holds it, overlap and all. Otherwise the
/// shortest path of at most [`FIT_STEPS`] axis moves is taken, each move just
/// clearing one rect the box still hits, and a tie takes the vertical move. A
/// keep-out with a [`KeepOutExitType::Toward`] exit offers only the move along
/// its direction.
/// Stateless on purpose - the same inputs give the same answer, so a box on
/// the boundary cannot flicker between two states it remembers.
pub(crate) fn fit_box(
    desired: Rect,
    view: Vec2,
    margin_px: f32,
    keep_outs: &[KeepOut],
    gap_px: f32,
) -> Vec2 {
    let margin_px = margin_px.max(0.0);
    let (room_min, room_max) = (Vec2::splat(margin_px), view - margin_px);
    let held = Vec2::new(
        hold_extent(desired.min.x, desired.max.x, room_min.x, room_max.x),
        hold_extent(desired.min.y, desired.max.y, room_min.y, room_max.y),
    );
    let box_ = Rect {
        min: desired.min + held,
        max: desired.max + held,
    };
    let grown: Vec<KeepOut> = keep_outs
        .iter()
        .map(|keep_out| KeepOut {
            rect: keep_out.rect.inflate(gap_px.max(0.0)),
            ..*keep_out
        })
        .collect();
    let at = |shift: Vec2| Rect {
        min: box_.min + shift,
        max: box_.max + shift,
    };
    let overlaps = |a: Rect, b: &Rect| {
        a.min.x < b.max.x && a.max.x > b.min.x && a.min.y < b.max.y && a.max.y > b.min.y
    };
    // Float slack so a move that lands exactly on the margin stays legal.
    const EDGE_SLACK_PX: f32 = 1e-3;
    let in_room = |rect: Rect| {
        rect.min.x >= room_min.x - EDGE_SLACK_PX
            && rect.min.y >= room_min.y - EDGE_SLACK_PX
            && rect.max.x <= room_max.x + EDGE_SLACK_PX
            && rect.max.y <= room_max.y + EDGE_SLACK_PX
    };

    let mut best: Option<Vec2> = None;
    let mut frontier = vec![Vec2::ZERO];
    for _ in 0..=FIT_STEPS {
        let mut next = Vec::new();
        for shift in frontier {
            if best.is_some_and(|best| shift.length() >= best.length()) {
                continue;
            }
            let moved = at(shift);
            let mut hit = grown
                .iter()
                .filter(|keep_out| overlaps(moved, &keep_out.rect))
                .peekable();
            if hit.peek().is_none() {
                best = Some(shift);
                continue;
            }
            for &KeepOut { rect, exit } in hit {
                // Vertical moves first, so the strict `<` above leaves a tie
                // to them.
                for step in [
                    Vec2::new(0.0, rect.min.y - moved.max.y),
                    Vec2::new(0.0, rect.max.y - moved.min.y),
                    Vec2::new(rect.min.x - moved.max.x, 0.0),
                    Vec2::new(rect.max.x - moved.min.x, 0.0),
                ] {
                    let along_exit = match exit {
                        KeepOutExitType::Shortest => true,
                        KeepOutExitType::Toward(way) => step.dot(way) > 0.0,
                    };
                    if along_exit && in_room(at(shift + step)) {
                        next.push(shift + step);
                    }
                }
            }
        }
        frontier = next;
    }
    held + best.unwrap_or(Vec2::ZERO)
}

/// The most axis moves [`fit_box`] chains to clear its keep-outs. Three clears
/// a box wedged in a corner between two panels and a label; the HUD has a few
/// panels and labels, so the search stays small.
const FIT_STEPS: usize = 3;

/// Direction from the viewport center toward an off-screen projected point.
/// Falls back to straight down when the point sits on the center.
fn direction_from_center(pos: Vec2, center: Vec2) -> Vec2 {
    (pos - center).try_normalize().unwrap_or(Vec2::Y)
}

/// Screen direction toward an anchor that does not project (behind the
/// camera): its camera-space offset flattened onto the view plane, with y
/// flipped because viewport y grows downward. Falls back to straight down
/// for a point exactly on the camera axis.
fn behind_camera_direction(view_pos: Vec3) -> Vec2 {
    Vec2::new(view_pos.x, -view_pos.y)
        .try_normalize()
        .unwrap_or(Vec2::Y)
}

/// Rotation (radians, for [`Rot2`]) that turns up-pointing arrow art toward
/// `dir` in viewport coordinates (x right, y down).
fn arrow_angle(dir: Vec2) -> f32 {
    dir.x.atan2(-dir.y)
}

/// A camera's projection in UI px: the px a [`Node`]'s `Val::Px` counts.
///
/// [`Camera::world_to_viewport`] and [`Camera::logical_viewport_size`] answer
/// in window logical px. The UI multiplies every `Val::Px` by [`UiScale`], so
/// a window px is `1 / UiScale` UI px. Every indicator converts here, once;
/// without it a 150% interface draws each indicator half as far again from
/// the view's corner as its anchor.
#[derive(Clone, Copy)]
pub(crate) struct UiProjection<'a> {
    camera: &'a Camera,
    pose: &'a GlobalTransform,
    ui_scale: f32,
}

impl<'a> UiProjection<'a> {
    /// The projection of `camera` at `pose` for a UI drawn at `ui_scale`.
    pub(crate) fn new(camera: &'a Camera, pose: &'a GlobalTransform, ui_scale: &UiScale) -> Self {
        Self {
            camera,
            pose,
            ui_scale: ui_scale.0,
        }
    }

    /// The size of the view, or `None` while the camera has no target.
    pub(crate) fn view_size(&self) -> Option<Vec2> {
        self.camera
            .logical_viewport_size()
            .map(|size| size / self.ui_scale)
    }

    /// Where `world` lands on the view, or `None` when it does not project
    /// (behind the camera).
    pub(crate) fn point(&self, world: Vec3) -> Option<Vec2> {
        self.camera
            .world_to_viewport(self.pose, world)
            .ok()
            .map(|point| point / self.ui_scale)
    }

    /// The camera's right vector in the world.
    pub(crate) fn right(&self) -> Dir3 {
        self.pose.right()
    }
}

/// The on-screen RADIUS (px) of a world-space bounding radius about
/// `anchor_pos`: project a point one radius toward the camera's right and read
/// the pixel distance from the anchor's own projected point. Only the anchor
/// centre has to project, which keeps this robust when a close target's far
/// corners fall behind the camera. `None` when the offset point does not
/// project.
fn projected_radius_px(
    world_radius: f32,
    anchor_pos: Vec3,
    center: Vec2,
    projection: UiProjection,
) -> Option<f32> {
    let edge = projection.point(anchor_pos + projection.right() * world_radius)?;
    Some(center.distance(edge))
}

/// The radius of each anchor's solid-collider bounding sphere
/// ([`subtree_bounding_sphere`]), walked once for each physics step.
///
/// avian writes [`ColliderAabb`] only in a fixed step, so every indicator of
/// every frame up to the next step reads the same boxes. The walk visits the
/// whole subtree, and a ship is hundreds of entities.
#[derive(SystemParam)]
struct AnchorSpheres<'w, 's> {
    fixed: Res<'w, Time<Fixed>>,
    q_children: Query<'w, 's, &'static Children>,
    q_aabb: Query<'w, 's, &'static ColliderAabb, Without<Sensor>>,
    q_body_radius: Query<'w, 's, &'static BodyRadius>,
    /// The fixed clock the radii were read at.
    read_at: Local<'s, Duration>,
    radii: Local<'s, EntityHashMap<f32>>,
}

impl AnchorSpheres<'_, '_> {
    /// Drop the radii of an earlier step. Call it once a frame, before the
    /// first read.
    fn refresh(&mut self) {
        let now = self.fixed.elapsed();
        if *self.read_at != now {
            *self.read_at = now;
            self.radii.clear();
        }
    }

    /// The radius of `entity`'s sphere, or `None` when no solid collider
    /// stands in its subtree.
    fn radius(&mut self, entity: Entity) -> Option<f32> {
        // An empty answer is not kept: a body can get its colliders between
        // two steps.
        if let Some(radius) = self.radii.get(&entity) {
            return Some(*radius);
        }
        let (_, radius) = subtree_bounding_sphere(entity, &self.q_children, &self.q_aabb)?;
        self.radii.insert(entity, radius);
        Some(radius)
    }
}

/// The world-space bounding radius of what the player SEES of `entity`: the
/// radius of its subtree's solid-collider bounding sphere
/// ([`AnchorSpheres`]), and failing that its authored [`BodyRadius`].
///
/// The fallback is what makes a nav beacon work: its only collider is the
/// trigger sphere the walk deliberately skips, and its published body radius
/// is the orb the chip has to clear. `None` when neither is available - an
/// anchor that has not spawned its colliders yet keeps whatever floor the
/// consumer authored.
fn anchor_world_radius(entity: Entity, spheres: &mut AnchorSpheres) -> Option<f32> {
    spheres.radius(entity).or_else(|| {
        spheres
            .q_body_radius
            .get(entity)
            .ok()
            .map(|radius| **radius)
    })
}

/// The push (px) that stands a `size` widget clear of its anchor: out to the
/// anchor's projected edge, plus the authored visual gap, plus the widget's own
/// reach along the push direction - never less than the authored floor.
///
/// The widget's reach is the support of its box along the direction, so a wide
/// chip pushed up clears by its half-height and the same chip pushed sideways
/// clears by its half-width.
fn clearance_offset(
    clearance: &ScreenIndicatorClearance,
    size: Vec2,
    world_radius: Option<f32>,
    anchor_pos: Vec3,
    projected: Option<Vec2>,
    projection: UiProjection,
) -> Vec2 {
    let Some(direction) = clearance.direction.try_normalize() else {
        return Vec2::ZERO;
    };
    let edge = match (world_radius, projected) {
        (Some(radius), Some(center)) => {
            projected_radius_px(radius, anchor_pos, center, projection).unwrap_or(0.0)
        }
        _ => 0.0,
    };
    let reach = (direction.x.abs() * size.x + direction.y.abs() * size.y) * 0.5;
    direction * (edge + clearance.gap_px + reach).max(clearance.min_px)
}

/// Indicator size (px) for the frame. `ApparentSize` measures the anchor
/// entity's on-screen extent: take the world bounding-sphere radius from the
/// subtree's collider AABBs, project a point one radius to the camera's
/// right, and read the pixel distance from the projected center - so the
/// size grows with apparent size and shrinks with distance. Only the center
/// must project, which keeps this robust when a close target's far corners
/// fall behind the camera. Falls back to `min_px` for `Point` anchors, for
/// entities without NON-SENSOR collider AABBs (the frame they spawned, or
/// a sensor-only body like a locked beacon), and when the anchor itself
/// did not project.
fn indicator_size(
    computed: &ComputedNode,
    size_mode: ScreenIndicatorSize,
    anchor_entity: Option<Entity>,
    anchor_pos: Vec3,
    projected: Option<Vec2>,
    projection: UiProjection,
    spheres: &mut AnchorSpheres,
) -> Vec2 {
    match size_mode {
        ScreenIndicatorSize::Fixed(size) => size,
        // Logical px: `ComputedNode::size` is PHYSICAL, and left/top are Val::Px.
        ScreenIndicatorSize::Content => computed.size() * computed.inverse_scale_factor(),
        ScreenIndicatorSize::ApparentSize { min_px, scale } => {
            let fallback = Vec2::splat(min_px);
            let (Some(entity), Some(center)) = (anchor_entity, projected) else {
                return fallback;
            };
            let Some(radius) = spheres.radius(entity) else {
                return fallback;
            };
            projected_radius_px(radius * scale, anchor_pos, center, projection)
                .map(|px| Vec2::splat((2.0 * px).max(min_px)))
                .unwrap_or(fallback)
        }
    }
}

/// Project every indicator to its anchor: resolve the anchor (a missing one
/// hides the node), project through the [`ScreenIndicatorCamera`], size the
/// node, apply the pixel offset, and apply the off-screen policy including
/// the direction arrow. Then fit every [`ScreenLabelType`] label clear of the
/// fixed panels and of the labels fitted before it. A
/// [`ScreenIndicatorYieldedMarker`] indicator hides and takes no part in the
/// fit.
#[expect(
    clippy::type_complexity,
    clippy::too_many_arguments,
    reason = "one query term per anchor placement input"
)]
fn update_screen_indicators(
    mut q_indicator: Query<
        (
            Entity,
            &ScreenIndicatorAnchor,
            &ScreenIndicatorSize,
            &ScreenIndicatorOffset,
            Option<&ScreenIndicatorClearance>,
            &ScreenIndicatorOffscreen,
            Option<&ScreenLabelType>,
            Option<&mut ScreenIndicatorAnchorInView>,
            Has<ScreenIndicatorYieldedMarker>,
            &ComputedNode,
            &UiGlobalTransform,
            &mut Node,
            &mut Visibility,
        ),
        (With<ScreenIndicatorMarker>, Without<TargetInsetHudMarker>),
    >,
    // This runs BEFORE this frame's transform propagation (UI layout comes
    // first in PostUpdate), so `GlobalTransform` still holds last frame's
    // poses. TransformHelper composes fresh `Transform`s instead: the
    // camera pose the chase camera just wrote and the eased anchor poses
    // the frame will render with. HUD-scale anchor counts make the
    // per-entity hierarchy walk negligible.
    transform_helper: TransformHelper,
    q_children: Query<&Children>,
    mut spheres: AnchorSpheres,
    q_nested: Query<(), With<ScreenIndicatorMarker>>,
    q_drawn: Query<
        (&ComputedNode, &UiGlobalTransform, &InheritedVisibility),
        Without<ScreenIndicatorMarker>,
    >,
    mut q_arrow: Query<
        (&mut UiTransform, &mut Visibility),
        (
            With<ScreenIndicatorArrowMarker>,
            Without<ScreenIndicatorMarker>,
            Without<TargetInsetHudMarker>,
        ),
    >,
    q_camera: Query<(Entity, &Camera), With<ScreenIndicatorCamera>>,
    ui_scale: Res<UiScale>,
    keep_outs: HudKeepOuts,
    q_dock: LaidOutDock,
    q_ids: Query<&EntityId>,
) {
    // Without a projection camera every indicator hides, rather than freezing
    // at a stale position. More than one tagged camera is a consumer bug:
    // warn and project through the first, so indicators stay live and the
    // problem stays diagnosable (an Option<Single> would silently skip the
    // whole system and freeze every indicator instead).
    let mut cameras = q_camera.iter();
    let camera = cameras.next();
    if cameras.next().is_some() {
        warn_once!(
            "update_screen_indicators: multiple ScreenIndicatorCamera cameras, using the first"
        );
    }
    let view = camera.and_then(|(camera_entity, camera)| {
        let camera_transform = transform_helper
            .compute_global_transform(camera_entity)
            .ok()?;
        let viewport = UiProjection::new(camera, &camera_transform, &ui_scale).view_size()?;
        Some((camera, camera_transform, viewport))
    });
    let Some((camera, camera_transform, viewport)) = view else {
        for (_, _, size_mode, .., mut node, mut visibility) in &mut q_indicator {
            hide_indicator(*size_mode, &mut node, &mut visibility);
        }
        return;
    };
    let camera_transform = &camera_transform;
    let projection = UiProjection::new(camera, camera_transform, &ui_scale);

    spheres.refresh();

    // A label is written after every label of an earlier type is placed.
    let mut labels: Vec<PlacedLabel> = Vec::new();
    for (
        entity,
        anchor,
        size_mode,
        offset,
        clearance,
        offscreen,
        label,
        anchor_in_view,
        yielded,
        computed,
        drawn,
        mut node,
        mut visibility,
    ) in &mut q_indicator
    {
        // Resolve the anchor to a world position; entity anchors follow their
        // freshly composed pose and hide when the entity no longer resolves.
        let Some(kind) = **anchor else {
            hide_indicator(*size_mode, &mut node, &mut visibility);
            continue;
        };
        let (anchor_pos, anchor_entity) = match kind {
            ScreenIndicatorAnchorKind::Entity(anchor_entity) => {
                let Ok(transform) = transform_helper.compute_global_transform(anchor_entity) else {
                    hide_indicator(*size_mode, &mut node, &mut visibility);
                    continue;
                };
                (transform.translation(), Some(anchor_entity))
            }
            ScreenIndicatorAnchorKind::Point(point) => (point, None),
        };
        if !anchor_pos.is_finite() {
            hide_indicator(*size_mode, &mut node, &mut visibility);
            continue;
        }

        // Err here means the anchor does not project (behind the camera); the
        // viewport size was checked above.
        let projected = projection.point(anchor_pos);
        let anchor_shows = projected.is_some_and(|pos| in_view(pos, viewport));
        if let Some(mut anchor_in_view) = anchor_in_view {
            anchor_in_view.set_if_neq(ScreenIndicatorAnchorInView(anchor_shows));
        }
        // Decided before the fit below, so a yielded label takes no room
        // another label then gives way to.
        if yielded {
            hide_indicator(*size_mode, &mut node, &mut visibility);
            update_arrows(entity, None, &q_children, &q_nested, &mut q_arrow);
            continue;
        }
        let view_pos = camera_transform
            .affine()
            .inverse()
            .transform_point3(anchor_pos);

        // Sized BEFORE placement: a clearance offset stands the widget's own
        // near edge off the anchor, so the push cannot be known until the box
        // is.
        let size = indicator_size(
            computed,
            *size_mode,
            anchor_entity,
            anchor_pos,
            projected,
            projection,
            &mut spheres,
        );
        let offset = **offset
            + clearance.map_or(Vec2::ZERO, |clearance| {
                clearance_offset(
                    clearance,
                    size,
                    anchor_entity.and_then(|entity| anchor_world_radius(entity, &mut spheres)),
                    anchor_pos,
                    projected,
                    projection,
                )
            });

        let placement = place(
            viewport,
            projected.map(|pos| pos + offset),
            anchor_shows,
            view_pos,
            *offscreen,
        );
        let Placement::Visible { center, arrow } = placement else {
            hide_indicator(*size_mode, &mut node, &mut visibility);
            continue;
        };

        // `Content` leaves the box to UI layout - writing width/height would
        // freeze the chip at last frame's size and it could never grow back.
        if !matches!(size_mode, ScreenIndicatorSize::Content) {
            node.width = Val::Px(size.x);
            node.height = Val::Px(size.y);
        }
        // Re-clamp a CLAMPED indicator now that its box is known. `place`
        // clamps the centre before anything has measured the node, and the
        // corner below then subtracts half the width - so a 180px chip clamped
        // to x = 20 draws from x = -70 and loses its first characters (the
        // beacon chip read `VEY 7.87 km` in any frame whose beacon was off past
        // a corner). A `Content` node's size is last frame's measurement, so a
        // chip that changes width is off by that change for exactly one frame.
        // A `Content` chip is held whole in view on screen too: its anchor can
        // stand nearer the edge than half the chip's width. A sized box is
        // not, since it must stay on the anchor it frames.
        let margin_px = match *offscreen {
            ScreenIndicatorOffscreen::ClampToEdge { margin_px }
            | ScreenIndicatorOffscreen::HideWithAnchor { margin_px } => margin_px,
            ScreenIndicatorOffscreen::Hide => 0.0,
        };
        let center = match *offscreen {
            ScreenIndicatorOffscreen::ClampToEdge { margin_px }
                if arrow.is_some() || matches!(size_mode, ScreenIndicatorSize::Content) =>
            {
                clamp_box_to_rect(center, size, viewport, margin_px)
            }
            _ => center,
        };
        visibility.set_if_neq(Visibility::Visible);
        match label {
            // An edge pointer on screen draws nothing, so it neither moves nor
            // claims room.
            Some(&kind) if kind != ScreenLabelType::EdgePointer || arrow.is_some() => {
                labels.push(PlacedLabel {
                    kind,
                    entity,
                    anchor_id: anchor_entity
                        .and_then(|anchor| q_ids.get(anchor).ok())
                        .map(|id| id.0.clone()),
                    anchor_pos,
                    center,
                    size,
                    drawn: drawn_extent(entity, size, computed, drawn, &q_children, &q_drawn),
                    margin_px,
                    arrow,
                    over_keys: arrow.is_some()
                        || matches!(*offscreen, ScreenIndicatorOffscreen::HideWithAnchor { .. }),
                });
            }
            _ => {
                node.left = Val::Px(center.x - size.x / 2.0);
                node.top = Val::Px(center.y - size.y / 2.0);
                update_arrows(entity, arrow, &q_children, &q_nested, &mut q_arrow);
            }
        }
    }

    // Within a type, screen order, then what the label stands on: its
    // anchor's durable id and its world point. Never the entity: entity order
    // is spawn bookkeeping, which a Load does not repeat, so a loaded world
    // fitted the same two chips the other way round. Two labels equal on every
    // key draw the same boxes in either order.
    labels.sort_by(|a, b| {
        a.kind
            .cmp(&b.kind)
            .then(a.center.y.total_cmp(&b.center.y))
            .then(a.center.x.total_cmp(&b.center.x))
            .then(a.size.x.total_cmp(&b.size.x))
            .then(a.size.y.total_cmp(&b.size.y))
            .then_with(|| a.anchor_id.cmp(&b.anchor_id))
            .then(a.anchor_pos.x.total_cmp(&b.anchor_pos.x))
            .then(a.anchor_pos.y.total_cmp(&b.anchor_pos.y))
            .then(a.anchor_pos.z.total_cmp(&b.anchor_pos.z))
    });
    let mut taken = keep_outs.shown(viewport);
    // A label pinned to an edge or held with its anchor stands over the whole
    // bottom-centre key row.
    let column =
        dock_top_px(&q_dock).map(|top| Rect::new(0.0, viewport.y - top, viewport.x, viewport.y));
    for label in labels {
        let drawn = Rect {
            min: label.center + label.drawn.min,
            max: label.center + label.drawn.max,
        };
        let shift = match column {
            Some(column) if label.over_keys => {
                let keep: Vec<KeepOut> = taken.iter().copied().chain([column.into()]).collect();
                fit_box(drawn, viewport, label.margin_px, &keep, LABEL_GAP_PX)
            }
            _ => fit_box(drawn, viewport, label.margin_px, &taken, LABEL_GAP_PX),
        };
        let center = label.center + shift;
        taken.push(KeepOut::from(Rect {
            min: drawn.min + shift,
            max: drawn.max + shift,
        }));
        if let Ok((.., mut node, _)) = q_indicator.get_mut(label.entity) {
            node.left = Val::Px(center.x - label.size.x / 2.0);
            node.top = Val::Px(center.y - label.size.y / 2.0);
        }
        // The arrow stays the edge clamp's alone: a label moved on screen
        // shows none.
        update_arrows(
            label.entity,
            label.arrow,
            &q_children,
            &q_nested,
            &mut q_arrow,
        );
    }
}

/// Hide an indicator and drop the box it was last placed at. A hidden node
/// keeps no place from the frames it showed: a Load spawns it unplaced, and
/// a kept place would make the two worlds lay out different boxes.
fn hide_indicator(
    size: ScreenIndicatorSize,
    node: &mut Mut<Node>,
    visibility: &mut Mut<Visibility>,
) {
    visibility.set_if_neq(Visibility::Hidden);
    let sized = !matches!(size, ScreenIndicatorSize::Content);
    let placed = node.left != Val::Auto
        || node.top != Val::Auto
        || (sized && (node.width != Val::Auto || node.height != Val::Auto));
    if placed {
        node.left = Val::Auto;
        node.top = Val::Auto;
        if sized {
            node.width = Val::Auto;
            node.height = Val::Auto;
        }
    }
}

/// A label placed from its anchor and waiting for its fit.
struct PlacedLabel {
    kind: ScreenLabelType,
    entity: Entity,
    /// The anchor's durable id; `None` for a point anchor or an anchor with
    /// none.
    anchor_id: Option<String>,
    /// The anchor's world point.
    anchor_pos: Vec3,
    /// Box centre (UI px) before the fit.
    center: Vec2,
    /// Box size (UI px).
    size: Vec2,
    /// What the label draws, relative to its box centre: the box and every
    /// shown descendant that hangs outside it (an arrow, a distance line).
    drawn: Rect,
    margin_px: f32,
    arrow: Option<Vec2>,
    /// Whether the label keeps clear of the whole bottom key row.
    over_keys: bool,
}

/// The extent a label draws, relative to its box centre: its own box of `size`
/// grown by every shown descendant's box from the last layout. Children hang
/// at fixed offsets from the box, so last frame's offsets hold for this frame.
/// Nested indicators place themselves and are left out.
fn drawn_extent(
    entity: Entity,
    size: Vec2,
    computed: &ComputedNode,
    transform: &UiGlobalTransform,
    q_children: &Query<&Children>,
    q_drawn: &Query<
        (&ComputedNode, &UiGlobalTransform, &InheritedVisibility),
        Without<ScreenIndicatorMarker>,
    >,
) -> Rect {
    let scale = computed.inverse_scale_factor();
    let origin = transform.translation * scale;
    let half = size / 2.0;
    let mut extent = Rect {
        min: -half,
        max: half,
    };
    let mut stack: Vec<Entity> = q_children
        .get(entity)
        .map(|children| children.iter().collect())
        .unwrap_or_default();
    while let Some(current) = stack.pop() {
        let Ok((child, child_transform, visible)) = q_drawn.get(current) else {
            continue;
        };
        if !visible.get() {
            continue;
        }
        let size = child.size() * child.inverse_scale_factor();
        if size.min_element() > 0.0 {
            let centre = child_transform.translation * child.inverse_scale_factor() - origin;
            extent = extent.union(Rect::from_center_size(centre, size));
        }
        if let Ok(children) = q_children.get(current) {
            stack.extend(children.iter());
        }
    }
    extent
}

/// Show and rotate (or hide) every [`ScreenIndicatorArrowMarker`] descendant
/// of `indicator`. Shown arrows use `Visibility::Inherited` so they still
/// vanish with the indicator. Nested indicators own their own arrows, so the
/// walk does not descend into them.
fn update_arrows(
    indicator: Entity,
    arrow_dir: Option<Vec2>,
    q_children: &Query<&Children>,
    q_nested: &Query<(), With<ScreenIndicatorMarker>>,
    q_arrow: &mut Query<
        (&mut UiTransform, &mut Visibility),
        (
            With<ScreenIndicatorArrowMarker>,
            Without<ScreenIndicatorMarker>,
            Without<TargetInsetHudMarker>,
        ),
    >,
) {
    let mut stack: Vec<Entity> = q_children
        .get(indicator)
        .map(|children| children.iter().collect())
        .unwrap_or_default();
    while let Some(current) = stack.pop() {
        if q_nested.contains(current) {
            continue;
        }
        if let Ok((mut ui_transform, mut visibility)) = q_arrow.get_mut(current) {
            match arrow_dir {
                Some(dir) => {
                    let rotation = Rot2::radians(arrow_angle(dir));
                    if ui_transform.rotation != rotation {
                        ui_transform.rotation = rotation;
                    }
                    visibility.set_if_neq(Visibility::Inherited);
                }
                None => {
                    visibility.set_if_neq(Visibility::Hidden);
                }
            }
        }
        if let Ok(children) = q_children.get(current) {
            stack.extend(children.iter());
        }
    }
}
