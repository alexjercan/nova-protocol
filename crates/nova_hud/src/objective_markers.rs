//! Objective marker HUD chips: one gold chip per [`ObjectiveMarkerTarget`]
//! entity - the marker's label plus live distance to the player ship - with
//! the indicator widget's `ClampToEdge` path, so an off-screen objective's chip
//! pins to the viewport edge and its chevron points at it. Where the nav beacon
//! chip says "a waypoint exists", this chip says "go HERE now": gold, a diamond
//! glyph instead of the beacon dot language, and a slow alpha breath so it
//! reads in peripheral vision without strobing.
//!
//! The full chip leads the player to the target, then settles. While the
//! target is out of view the full chip stays at the edge. In view it shows for
//! [`CHIP_OPEN_SECS`] after the tag lands, after its label changes, or after
//! the target comes back from [`REOPEN_AWAY_SECS`] or more out of view; then
//! only the gold diamond and the range stay, standing on the target above its
//! allegiance triangle. A lock does not reopen it: the target inset's lock
//! lines carry the name and the range. A tag with no label has nothing to read,
//! so in view it is the mark from the start.
//!
//! A tag can be the NEXT one of a path ([`ObjectiveMarkerTarget::next`]). It is
//! a small hollow diamond in view and nothing out of view, so the player sees
//! where the path goes and has one place to fly to.
//!
//! The chip SHAPE - layer, pill, label leaf, chevron, despawn and the
//! label-plus-distance walk - is [`anchored_chip`](super::anchored_chip)'s,
//! shared with the beacon chips. What is the objective's own lives here: the
//! gold tone and geometry, the diamond identity glyph and its settled mark, the
//! dwell, and the breath.
//!
//! Chrome tier, like the beacon chips - the same nav-chip family.

use bevy::prelude::*;
use nova_events::units::prelude::*;
use nova_gameplay::prelude::*;
use nova_ui::{
    hud::ChipTone,
    theme::BORDER_W,
    widget::{metrics, UiText},
};

use super::{
    allegiance_markers::MARKER_TOP_CLEARANCE, anchored_chip::prelude::*,
    hud_notice::NOTICE_DWELL_SECS, screen_indicator::prelude::*, OBJECTIVE_GOLD,
};

/// The objective marker chip layer marker, its shown look,
/// `ObjectiveMarkersHudPlugin` and `ObjectiveChipSystems`.
pub mod prelude {
    pub use super::{
        ObjectiveChipDwell, ObjectiveChipSystems, ObjectiveChipType, ObjectiveMarkerChipHudMarker,
        ObjectiveMarkersHudPlugin, ResumedObjectiveChip,
    };
}

/// The drawn height of the one-line chip: the label's line box, the pad above
/// and below it, and the two borders.
const CHIP_HEIGHT_PX: f32 =
    metrics::TEXT_CHIP * LABEL_LINE_HEIGHT + 2.0 * (metrics::GAP_S + BORDER_W);
/// Bevy's default line height, as a multiple of the font size.
const LABEL_LINE_HEIGHT: f32 = 1.2;

/// How the chip stands off its target so the label never sits on the mesh: a
/// small gap above the allegiance triangle, measured from the target's own
/// projected silhouette. A body with no triangle (a station, a beacon) keeps
/// the same height, like [`MARK_CLEARANCE`].
const CHIP_CLEARANCE: ScreenIndicatorClearance = ScreenIndicatorClearance {
    direction: MARKER_TOP_CLEARANCE.direction,
    gap_px: MARKER_TOP_CLEARANCE.gap_px + metrics::GAP_S,
    min_px: MARKER_TOP_CLEARANCE.min_px + metrics::GAP_S + CHIP_HEIGHT_PX / 2.0,
};

/// The room an objective takes above the allegiance triangle of its target:
/// the gap and the full chip, which is taller than the settled diamond.
pub(crate) const OBJECTIVE_STACK_PX: f32 = metrics::GAP_S + CHIP_HEIGHT_PX;

/// The objective chip's chevron: the beacon chip's, in objective gold.
const CHEVRON: AnchoredChipChevron = AnchoredChipChevron {
    arrow_px: 16.0,
    stroke_len_px: 11.0,
    stroke_thick_px: 2.0,
    color: OBJECTIVE_GOLD,
};

/// The settled diamond: a square rotated 45 degrees, standing on the target in
/// view - the marker's identity mark. Filled on the target, hollow on the next
/// one.
const DIAMOND_PX: f32 = 12.0;
const DIAMOND_BORDER_PX: f32 = 2.0;

/// The same diamond as a glyph inside the chip, left of the label. Turned 45
/// degrees, its diagonal is the label's font size, so the glyph stands as
/// tall as the text and never sets the chip's height.
const GLYPH_PX: f32 = metrics::TEXT_CHIP / std::f32::consts::SQRT_2;

/// Half the drawn height of the diamond: a square turned 45 degrees reaches
/// half its diagonal above and below its centre.
const DIAMOND_REACH_PX: f32 = DIAMOND_PX * std::f32::consts::SQRT_2 / 2.0;

/// How the settled diamond stands off its target: a small gap above the
/// allegiance triangle, so on a ship the two read as one stack and neither
/// covers the other. A body with no triangle (a station, a beacon) keeps the
/// same height.
const MARK_CLEARANCE: ScreenIndicatorClearance = ScreenIndicatorClearance {
    direction: MARKER_TOP_CLEARANCE.direction,
    gap_px: MARKER_TOP_CLEARANCE.gap_px + metrics::GAP_S + DIAMOND_REACH_PX - DIAMOND_PX / 2.0,
    min_px: MARKER_TOP_CLEARANCE.min_px + metrics::GAP_S + DIAMOND_REACH_PX,
};

/// How long the full chip shows on a target in view before it settles to the
/// diamond: the HUD notice dwell, so short-lived HUD text keeps one rhythm.
const CHIP_OPEN_SECS: f32 = NOTICE_DWELL_SECS;

/// How long a target must stay out of view before its return reopens the full
/// chip. A ship that weaves along the screen edge does not reopen it on every
/// pass.
const REOPEN_AWAY_SECS: f32 = 1.0;

/// Alpha breath of the whole chip: slow and shallow - noticeable in
/// peripheral vision, not a strobe.
const BREATH_PERIOD_SECS: f32 = 1.25;
const BREATH_ALPHA_MIN: f32 = 0.7;
const BREATH_ALPHA_MAX: f32 = 1.0;

/// Marker for one objective marker chip layer (one per marked entity). The
/// family tag: every shared chip system is gated on it, so a query that walks
/// into an objective chip can never reach a beacon's.
#[derive(Component, Debug, Clone, Reflect)]
pub struct ObjectiveMarkerChipHudMarker;

/// What an objective chip layer draws. Lives on the layer; written each frame
/// by the settle pass in [`ObjectiveChipSystems`].
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Reflect)]
pub enum ObjectiveChipType {
    /// The full chip: diamond, label and range in the gold pill. Always the
    /// look while the target is out of view, pinned to the edge.
    Full,
    /// The diamond and the range, standing on the target in view.
    Mark,
}

/// The objective chip's settle pass, in PostUpdate after
/// [`ScreenIndicatorSystems`] (it reads whether each target is in view) and
/// before UI layout. A reader of [`ObjectiveChipType`] orders after it.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct ObjectiveChipSystems;

/// The dwell of one chip layer: which label it last opened for, how long the
/// full chip has left on a target in view, and how long the target has been
/// out of view.
#[derive(Component, Debug, Clone, Default, PartialEq, Reflect)]
#[reflect(opaque, Debug)]
pub struct ObjectiveChipDwell {
    /// The tag label the chip last opened for; `None` until the first pass.
    pub label: Option<String>,
    /// Seconds the full chip still shows on a target in view.
    pub open_secs: f32,
    /// Seconds the target has been out of view; `None` while in view.
    pub away_secs: Option<f32>,
}

/// On a marked entity whose chip a Load puts back before the tag lands: the
/// chip layer spawns with this dwell and look instead of opening fresh.
#[derive(Component, Debug, Clone)]
pub struct ResumedObjectiveChip {
    /// The saved dwell.
    pub dwell: ObjectiveChipDwell,
    /// What the saved chip drew.
    pub shown: ObjectiveChipType,
}

impl ObjectiveChipDwell {
    /// Advance the dwell by `dt` seconds for a tag reading `label` whose
    /// target is `in_view`, and answer what the chip draws.
    fn step(&mut self, label: &str, in_view: bool, dt: f32) -> ObjectiveChipType {
        self.open_secs = (self.open_secs - dt).max(0.0);
        // A tag with no name has nothing to open for.
        let open_secs = if label.is_empty() {
            0.0
        } else {
            CHIP_OPEN_SECS
        };
        if self.label.as_deref() != Some(label) {
            self.label = Some(label.to_owned());
            self.open_secs = open_secs;
        }
        if !in_view {
            self.away_secs = Some(self.away_secs.unwrap_or(0.0) + dt);
            return ObjectiveChipType::Full;
        }
        if self
            .away_secs
            .take()
            .is_some_and(|away| away >= REOPEN_AWAY_SECS)
        {
            self.open_secs = open_secs;
        }
        if self.open_secs > 0.0 {
            ObjectiveChipType::Full
        } else {
            ObjectiveChipType::Mark
        }
    }
}

/// Marker for the diamond identity glyph, so tests and future drivers can find
/// it without matching on its display [`Name`].
#[derive(Component, Debug, Clone, Reflect)]
struct ObjectiveMarkerDiamondMarker;

/// Marker for the settled diamond: an indicator of its own beside the chip, so
/// the chip and the mark each keep one fixed placement and the settle pass
/// only moves the anchor between them.
#[derive(Component, Debug, Clone, Reflect)]
struct ObjectiveMarkMarker;

/// The parts of the settled mark that only the target of now has: the fill of
/// the diamond and the range.
#[derive(Component, Debug, Clone, Reflect)]
struct ObjectiveMarkNowMarker;

/// Marker for a node whose color breathes with the chip: the diamond
/// border and the chevron strokes - NOT the label text, which stays at
/// full alpha for readability.
#[derive(Component, Debug, Clone, Reflect)]
struct ObjectiveMarkerBreathMarker;

impl AnchoredChipLabelSource for ObjectiveMarkerTarget {
    fn chip_label(&self) -> &str {
        &self.label
    }
}

/// UI bundle for one marked entity's chip layer: the full chip, which leads at
/// spawn, and the settled diamond, which waits with no anchor.
fn objective_marker_chip_hud(target: Entity) -> impl Bundle {
    (
        Name::new("ObjectiveMarkerChipHUD"),
        ObjectiveMarkerChipHudMarker,
        ObjectiveChipType::Full,
        ObjectiveChipDwell::default(),
        anchored_chip_layer(target),
        children![
            (
                Name::new("ObjectiveMarkerChipUI"),
                // The objective chip is the amber "do this now" member of the
                // chip family (demo 2 `.obj`).
                anchored_chip_node(
                    Some(target),
                    ChipTone::Amber,
                    CHIP_CLEARANCE,
                    ScreenLabelType::Objective,
                ),
                ScreenIndicatorAnchorInView::default(),
                children![
                    objective_marker_diamond(),
                    (
                        Name::new("ObjectiveMarkerLabel"),
                        // The LABEL does not breathe: translucent gold over a
                        // bright planetoid was unreadable. Constant full gold
                        // + a tight dark shadow for contrast; the diamond and
                        // chevron carry the motion.
                        anchored_chip_label(
                            metrics::TEXT_CHIP,
                            OBJECTIVE_GOLD,
                            TextShadow {
                                offset: Vec2::splat(1.0),
                                color: Color::srgba(0.0, 0.0, 0.0, 0.9),
                            },
                        ),
                    ),
                    (
                        Name::new("ObjectiveMarkerArrow"),
                        anchored_chip_chevron(CHEVRON, ObjectiveMarkerBreathMarker),
                    ),
                ],
            ),
            objective_mark(),
        ],
    )
}

/// The diamond's own node: a `side_px` square with a gold border, turned 45
/// degrees by the [`diamond_paint`] beside it.
fn diamond_node(side_px: f32) -> Node {
    Node {
        width: Val::Px(side_px),
        height: Val::Px(side_px),
        border: UiRect::all(Val::Px(DIAMOND_BORDER_PX)),
        flex_shrink: 0.0,
        ..default()
    }
}

/// The diamond's turn and paint, shared by the chip's glyph and the settled
/// mark. It breathes with the chevron.
fn diamond_paint() -> impl Bundle {
    (
        ObjectiveMarkerBreathMarker,
        UiTransform {
            rotation: Rot2::degrees(45.0),
            ..default()
        },
        BorderColor::all(OBJECTIVE_GOLD),
    )
}

/// The diamond identity glyph: a hollow square border rotated 45 degrees
/// (the same UiTransform trick as the chevron strokes), riding INSIDE the pill
/// as the first in-flow flex item - `chip_node`'s `column_gap` spaces it from
/// the label and its `align_items: Center` centres it, so the same fill and
/// border back the mark as back the text. In flow rather than absolute at
/// `left: -14 px`, which only reads as "attached" while the pill is a
/// collapsed slab at the same origin.
fn objective_marker_diamond() -> impl Bundle {
    (
        Name::new("ObjectiveMarkerDiamond"),
        ObjectiveMarkerDiamondMarker,
        diamond_node(GLYPH_PX),
        diamond_paint(),
        Pickable::IGNORE,
    )
}

/// The settled mark: the same diamond as an indicator of its own, with no box
/// around it, and the range beside it. It hides with its target off screen, where
/// the full chip leads, and stays in view over a target that fills the screen. It
/// takes no part in the label fit: like the allegiance triangle it
/// marks its body and never moves off it.
fn objective_mark() -> impl Bundle {
    (
        Name::new("ObjectiveMark"),
        ObjectiveMarkMarker,
        ScreenIndicatorAnchorInView::default(),
        screen_indicator_node(
            ScreenIndicatorConfig {
                anchor: None,
                size: ScreenIndicatorSize::Fixed(Vec2::splat(DIAMOND_PX)),
                offset: Vec2::ZERO,
                offscreen: ScreenIndicatorOffscreen::HideWithAnchor {
                    margin_px: CHIP_EDGE_MARGIN_PX,
                },
            },
            // Not turned itself, so the range beside the diamond stands level.
            Node::default(),
        ),
        MARK_CLEARANCE,
        children![
            (
                diamond_node(DIAMOND_PX),
                diamond_paint(),
                Pickable::IGNORE,
                children![(
                    ObjectiveMarkNowMarker,
                    Node {
                        width: Val::Percent(100.0),
                        height: Val::Percent(100.0),
                        ..default()
                    },
                    ObjectiveMarkerBreathMarker,
                    BackgroundColor(OBJECTIVE_GOLD),
                    Pickable::IGNORE,
                )],
            ),
            (
                Name::new("ObjectiveMarkRange"),
                ObjectiveMarkNowMarker,
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(DIAMOND_PX + metrics::GAP),
                    top: Val::Px((DIAMOND_PX - metrics::TEXT_CHIP * LABEL_LINE_HEIGHT) / 2.0),
                    ..default()
                },
                UiText,
                Text::default(),
                TextLayout {
                    linebreak: LineBreak::NoWrap,
                    ..default()
                },
                TextFont::from_font_size(metrics::TEXT_CHIP),
                TextColor(OBJECTIVE_GOLD),
                TextShadow {
                    offset: Vec2::splat(1.0),
                    color: Color::srgba(0.0, 0.0, 0.0, 0.9),
                },
                Pickable::IGNORE,
            ),
        ],
    )
}

/// Draws one breathing gold chip (diamond glyph + label + edge chevron) per
/// [`ObjectiveMarkerTarget`] entity - the "do this now" objective cue (Chrome
/// tier) - and settles it to the diamond on a target in view.
/// Registers [`ObjectiveMarkerTarget`], adds the chip spawn/despawn observers,
/// runs the shared label updater plus `breathe_objective_markers` in Update
/// within [`super::NovaHudSystems`], and runs `settle_objective_chips` in
/// PostUpdate in [`ObjectiveChipSystems`].
#[derive(Default)]
pub struct ObjectiveMarkersHudPlugin;

impl Plugin for ObjectiveMarkersHudPlugin {
    fn build(&self, app: &mut App) {
        // Its pulse reads the presentation clock `NovaHudPlugin` advances.
        app.init_resource::<PresentationClock>();
        trace!("ObjectiveMarkersHudPlugin: build");

        app.register_type::<ObjectiveMarkerTarget>();
        app.register_type::<ObjectiveChipDwell>();
        app.register_type::<ObjectiveChipType>();

        app.add_observer(setup_objective_marker_chip);
        app.add_observer(
            despawn_anchored_chips::<ObjectiveMarkerTarget, ObjectiveMarkerChipHudMarker>,
        );
        app.add_systems(
            Update,
            (
                // The tag carries the name, so the label source needs no
                // further gate.
                update_anchored_chip_labels::<
                    ObjectiveMarkerChipHudMarker,
                    ObjectiveMarkerTarget,
                    (),
                >,
                breathe_objective_markers,
                write_the_mark_range,
            )
                .in_set(super::NovaHudSystems),
        );
        // The settle reads the in-view flag the placement writes this frame.
        // Its anchor writes place the chip or the mark from the next frame.
        app.configure_sets(
            PostUpdate,
            ObjectiveChipSystems
                .after(ScreenIndicatorSystems)
                .before(bevy::ui::UiSystems::Layout),
        );
        app.add_systems(
            PostUpdate,
            settle_objective_chips.in_set(ObjectiveChipSystems),
        );
    }
}

/// Every marked entity grows its chip the moment the tag lands, with the
/// dwell a Load put back when it carries one.
fn setup_objective_marker_chip(
    add: On<Add<ObjectiveMarkerTarget>>,
    mut commands: Commands,
    q_resumed: Query<&ResumedObjectiveChip>,
) {
    let target = add.entity;
    trace!("setup_objective_marker_chip: target {:?}", target);
    let mut layer = commands.spawn(objective_marker_chip_hud(target));
    if let Ok(resumed) = q_resumed.get(target) {
        layer.insert((resumed.dwell.clone(), resumed.shown));
        commands.entity(target).remove::<ResumedObjectiveChip>();
    }
}

/// Step each chip's dwell and hand the anchor to the full chip or to the
/// settled diamond.
///
/// The in-view flag is read from whichever node holds the anchor now, the one
/// the widget placed this frame. It is the TARGET's own projection, so it does
/// not change when the look does.
fn settle_objective_chips(
    time: Res<Time>,
    mut q_layers: Query<
        (
            &AnchoredChipTarget,
            &Children,
            &mut ObjectiveChipDwell,
            &mut ObjectiveChipType,
        ),
        With<ObjectiveMarkerChipHudMarker>,
    >,
    q_tags: Query<&ObjectiveMarkerTarget>,
    mut q_nodes: Query<(
        &mut ScreenIndicatorAnchor,
        &ScreenIndicatorAnchorInView,
        Has<ObjectiveMarkMarker>,
    )>,
) {
    let dt = time.delta_secs();
    for (target, children, mut dwell, mut shown) in &mut q_layers {
        let Ok(tag) = q_tags.get(**target) else {
            continue;
        };
        let live_is_mark = *shown == ObjectiveChipType::Mark;
        let in_view = children
            .iter()
            .filter_map(|child| q_nodes.get(child).ok())
            .find(|(_, _, is_mark)| *is_mark == live_is_mark)
            .is_some_and(|(_, in_view, _)| **in_view);
        let next = if tag.next {
            // The mark hides out of view by itself.
            *dwell = ObjectiveChipDwell::default();
            ObjectiveChipType::Mark
        } else {
            dwell.step(&tag.label, in_view, dt)
        };
        shown.set_if_neq(next);
        for child in children.iter() {
            let Ok((mut anchor, _, is_mark)) = q_nodes.get_mut(child) else {
                continue;
            };
            let live = is_mark == (next == ObjectiveChipType::Mark);
            let wanted = live.then_some(ScreenIndicatorAnchorKind::Entity(**target));
            if **anchor != wanted {
                **anchor = wanted;
            }
        }
    }
}

/// Write the range beside each settled diamond, and take it and the fill off
/// the mark of a next target.
fn write_the_mark_range(
    q_layers: Query<&AnchoredChipTarget, With<ObjectiveMarkerChipHudMarker>>,
    q_tags: Query<(&ObjectiveMarkerTarget, &GlobalTransform)>,
    q_player: Query<&GlobalTransform, With<PlayerSpaceshipMarker>>,
    q_parents: Query<&ChildOf>,
    mut q_parts: Query<
        (Entity, &mut Node, Option<&mut Text>),
        (With<ObjectiveMarkNowMarker>, Without<AnchoredChipTarget>),
    >,
) {
    let player = q_player.iter().next();
    for (part, mut node, text) in &mut q_parts {
        let Some((tag, place)) = q_parents
            .iter_ancestors(part)
            .find_map(|parent| q_layers.get(parent).ok())
            .and_then(|target| q_tags.get(**target).ok())
        else {
            continue;
        };
        let display = if tag.next {
            Display::None
        } else {
            Display::Flex
        };
        if node.display != display {
            node.display = display;
        }
        let Some(mut text) = text else {
            continue;
        };
        let range = player.map_or_else(String::new, |player| {
            let distance = player.translation().distance(place.translation());
            nova_ui::units::distance(Meters::from_engine(distance))
        });
        if text.0 != range {
            text.0 = range;
        }
    }
}

/// The breath wave at `elapsed` seconds: the alpha every chip color node
/// carries this frame. One shared wave (not per-chip phase) - simultaneous
/// markers breathing in unison read as one system.
fn breath_alpha(elapsed_secs: f32) -> f32 {
    let t = elapsed_secs * std::f32::consts::TAU / BREATH_PERIOD_SECS;
    let wave = 0.5 + 0.5 * t.sin();
    BREATH_ALPHA_MIN + (BREATH_ALPHA_MAX - BREATH_ALPHA_MIN) * wave
}

/// Breathe every chip's gold GLYPHS - the diamond border and the chevron
/// strokes - with the shared wave. The label text deliberately does NOT
/// breathe: thinning the label to 0.7 alpha broke readability over
/// bright scene content; the
/// glyphs carry all the motion.
fn breathe_objective_markers(
    clock: Res<PresentationClock>,
    mut q_border: Query<&mut BorderColor, With<ObjectiveMarkerBreathMarker>>,
    mut q_background: Query<&mut BackgroundColor, With<ObjectiveMarkerBreathMarker>>,
) {
    let alpha = breath_alpha(clock.secs());
    let breathed = OBJECTIVE_GOLD.with_alpha(OBJECTIVE_GOLD.alpha() * alpha);
    for mut border in &mut q_border {
        *border = BorderColor::all(breathed);
    }
    for mut background in &mut q_background {
        background.0 = breathed;
    }
}
