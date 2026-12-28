//! Off-screen target/threat edge indicators: an arrow clamped to the screen
//! edge pointing at each tracked entity - the active lock, the multi-target
//! candidates, and committed hostile torpedoes - so the player knows where
//! to turn.
//!
//! First consumer of the screen-indicator widget's `ClampToEdge` +
//! [`ScreenIndicatorArrowMarker`] path: each indicator's only visible
//! content is the arrow, and the widget shows/rotates the arrow ONLY while
//! the anchor is off-screen (or behind the camera), so on-screen entities
//! render nothing extra - no visibility coordination with the reticle or
//! the candidate brackets is needed. A target with a gold objective chip is
//! the one exception: out of view, the chip leads from the edge and the arrow
//! stands down.

use bevy::{ecs::system::SystemParam, prelude::*};
use nova_events::units::prelude::*;
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;
use nova_ui::{theme::combat, widget::UiText};

use crate::prelude::*;

/// Square size (px) of one edge-arrow node. Sized to read at a glance
/// from the screen edge; the first cut's 14 px was too small.
const ARROW_PX: f32 = 24.0;

/// Chevron stroke length / thickness (px), and the stroke placement inside
/// the arrow node (two bars rotated +-45 degrees meeting at the top-center
/// apex, forming an up-pointing "^" - the orientation the widget's rotation
/// expects).
const STROKE_LEN_PX: f32 = 16.0;
const STROKE_THICK_PX: f32 = 3.0;

/// Inset (px) from the viewport edges the arrows clamp to. Slightly outside
/// the keybind cluster and readout margins so edge arrows read as a frame,
/// with room for the distance label under the arrow.
const EDGE_MARGIN_PX: f32 = 30.0;

/// Distance-label font size (px).
const LABEL_FONT_PX: f32 = 10.0;

/// Committed hostile torpedoes: the inbound family at full presence.
const TORPEDO_COLOR: Color = combat::at(combat::INBOUND, 0.95);

/// Tracked candidates that are not the lock: the same red, dimmed to a
/// bracket overlay. It read a shade cooler than the torpedo arrow for no
/// reason anyone wrote down.
const CANDIDATE_COLOR: Color = combat::at(combat::INBOUND, 0.45);

/// The combat-lock arrow follows the reticle's slot color (torpedo_target.rs):
/// always combat-red - red = combat lock, white = travel lock, everywhere.
/// (The relation tint it used to mirror is retired.)
const LOCK_COLOR: Color = nova_ui::theme::semantic::THREAT;

/// The `edge_indicators_hud` spawner, the indicator kind and marker components, and
/// `EdgeIndicatorsHudPlugin`.
pub mod prelude {
    pub use super::{
        edge_indicators_hud, EdgeIndicatorKind, EdgeIndicatorLabelMarker, EdgeIndicatorMarker,
        EdgeIndicatorTarget, EdgeIndicatorsHudMarker, EdgeIndicatorsHudPlugin, HostileTorpedoes,
    };
}

/// Marker for the full-screen edge-indicator layer.
#[derive(Component, Debug, Clone, Reflect)]
pub struct EdgeIndicatorsHudMarker;

/// Marker for one edge-indicator node.
#[derive(Component, Debug, Clone, Reflect)]
pub struct EdgeIndicatorMarker;

/// Marker for the distance label under an edge arrow.
#[derive(Component, Debug, Clone, Reflect)]
pub struct EdgeIndicatorLabelMarker;

/// The tracked entity this indicator points at.
#[derive(Component, Debug, Clone, Deref, DerefMut, Reflect)]
pub struct EdgeIndicatorTarget(pub Entity);

/// Why the entity is tracked; decides the arrow tint. An entity that
/// qualifies more than one way gets ONE indicator with the highest-priority
/// kind (Lock > Torpedo > Candidate).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Reflect)]
pub enum EdgeIndicatorKind {
    /// The active combat lock, combat-red like the reticle.
    Lock,
    /// A committed hostile torpedo - a threat to run from.
    Torpedo,
    /// A tracked multi-target candidate that is not the lock.
    Candidate,
}

/// UI bundle for the edge-indicator layer. Indicators are spawned under it
/// by `sync_edge_indicators`, one per tracked entity.
pub fn edge_indicators_hud() -> impl Bundle {
    (
        Name::new("EdgeIndicatorsHUD"),
        EdgeIndicatorsHudMarker,
        screen_indicator_layer(),
    )
}

/// Bundle for one edge indicator: a small clamped screen indicator whose
/// only content is the arrow chevron, so it is invisible while its anchor
/// is on-screen (the widget hides the arrow) and an edge-clamped pointer
/// while it is not.
fn edge_indicator(target: Entity, kind: EdgeIndicatorKind, color: Color) -> impl Bundle {
    (
        Name::new("EdgeIndicator"),
        EdgeIndicatorMarker,
        EdgeIndicatorTarget(target),
        kind,
        ScreenLabelType::EdgePointer,
        screen_indicator(ScreenIndicatorConfig {
            anchor: Some(ScreenIndicatorAnchorKind::Entity(target)),
            size: ScreenIndicatorSize::Fixed(Vec2::splat(ARROW_PX)),
            offset: Vec2::ZERO,
            offscreen: ScreenIndicatorOffscreen::ClampToEdge {
                margin_px: EDGE_MARGIN_PX,
            },
        }),
        children![
            edge_arrow(color),
            (
                // Distance readout under the arrow; a SIBLING of the arrow
                // node (the widget rotates the arrow), driven by
                // update_edge_labels and visible only while the arrow is.
                Name::new("EdgeIndicatorLabel"),
                EdgeIndicatorLabelMarker,
                Node {
                    position_type: PositionType::Absolute,
                    top: Val::Percent(100.0),
                    left: Val::Percent(50.0),
                    // Roughly center the short distance string under the
                    // arrow; UI layout has no translate(-50%), so a fixed
                    // half-width nudge stands in.
                    margin: UiRect {
                        left: Val::Px(-16.0),
                        top: Val::Px(2.0),
                        ..default()
                    },
                    ..default()
                },
                Text::new(""),
                TextFont::from_font_size(LABEL_FONT_PX),
                UiText,
                TextColor(color),
                Pickable::IGNORE,
                Visibility::Hidden,
            ),
        ],
    )
}

/// An up-pointing chevron built from two rotated bar nodes - UI-node art
/// like the candidate brackets, no image asset. The widget rotates the
/// WHOLE node toward the anchor via `UiTransform` and toggles its
/// visibility, so the strokes only carry their local +-45 degree tilt.
fn edge_arrow(color: Color) -> impl Bundle {
    let stroke = |left: f32, degrees: f32| {
        (
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(left),
                top: Val::Px(ARROW_PX / 2.0 - STROKE_THICK_PX / 2.0),
                width: Val::Px(STROKE_LEN_PX),
                height: Val::Px(STROKE_THICK_PX),
                ..default()
            },
            UiTransform {
                rotation: Rot2::degrees(degrees),
                ..default()
            },
            BackgroundColor(color),
            Pickable::IGNORE,
        )
    };

    (
        Name::new("EdgeIndicatorArrow"),
        ScreenIndicatorArrowMarker,
        Node {
            position_type: PositionType::Absolute,
            width: Val::Px(ARROW_PX),
            height: Val::Px(ARROW_PX),
            ..default()
        },
        UiTransform::default(),
        Visibility::Hidden,
        Pickable::IGNORE,
        children![
            // Left stroke "/" and right stroke "\" meeting at the apex.
            stroke(-0.7, -45.0),
            stroke(ARROW_PX - STROKE_LEN_PX + 0.7, 45.0),
        ],
    )
}

/// Keeps one edge-clamped arrow per off-screen tracked entity (the combat
/// lock, hostile torpedoes, multi-target candidates), tinted by kind.
/// Registers [`EdgeIndicatorKind`], runs `sync_edge_indicators` in Update
/// within [`super::NovaHudSystems`], runs `yield_edge_pointers_to_objective_chips`
/// in PostUpdate before `ScreenIndicatorSystems`, and runs `update_edge_labels`
/// in PostUpdate after `ScreenIndicatorSystems`, before UI layout.
#[derive(Default)]
pub struct EdgeIndicatorsHudPlugin;

impl Plugin for EdgeIndicatorsHudPlugin {
    fn build(&self, app: &mut App) {
        trace!("EdgeIndicatorsHudPlugin: build");

        app.register_type::<EdgeIndicatorKind>();
        app.add_systems(Update, sync_edge_indicators.in_set(super::NovaHudSystems));
        // The yield marks a pointer before the widget places and fits the
        // labels (ScreenIndicatorSystems), so a yielded pointer claims no
        // room another label gives way to.
        app.add_systems(
            PostUpdate,
            yield_edge_pointers_to_objective_chips.before(ScreenIndicatorSystems),
        );
        // The label mirrors the arrow's visibility, which the widget
        // writes in PostUpdate (ScreenIndicatorSystems) - mirroring from
        // Update would lag it by a frame, so the driver runs right after the
        // widget, still before UI layout consumes the text.
        app.add_systems(
            PostUpdate,
            update_edge_labels
                .after(ScreenIndicatorSystems)
                .before(bevy::ui::UiSystems::Layout),
        );
    }
}

/// The entities worth pointing at this frame, with the kind deciding the
/// tint. Pure so the tracking rule is unit-testable without UI: the lock
/// (any relation - it is also the GOTO designation), committed hostile
/// torpedoes, and the multi-target candidates, deduplicated with Lock
/// winning over the rest.
fn tracked_entities(
    lock: Option<Entity>,
    candidates: &[Entity],
    hostile_torpedoes: impl Iterator<Item = Entity>,
) -> Vec<(Entity, EdgeIndicatorKind)> {
    let mut wanted: Vec<(Entity, EdgeIndicatorKind)> = Vec::new();
    if let Some(target) = lock {
        wanted.push((target, EdgeIndicatorKind::Lock));
    }
    for torpedo in hostile_torpedoes {
        if lock != Some(torpedo) {
            wanted.push((torpedo, EdgeIndicatorKind::Torpedo));
        }
    }
    for &ship in candidates {
        if lock != Some(ship) {
            wanted.push((ship, EdgeIndicatorKind::Candidate));
        }
    }
    wanted
}

/// The committed torpedoes hostile to the player ship: the ones the edge
/// arrows point at. The process channel's player view lists the same set.
#[derive(SystemParam)]
pub struct HostileTorpedoes<'w, 's> {
    player: Query<'w, 's, (Entity, &'static Allegiance), With<PlayerSpaceshipMarker>>,
    torpedoes: Query<
        'w,
        's,
        (
            Entity,
            Option<&'static Allegiance>,
            Option<&'static ProjectileOwner>,
        ),
        (With<TorpedoProjectileMarker>, With<TorpedoTargetChosen>),
    >,
    terms: Query<'w, 's, HostilityTerms>,
}

impl HostileTorpedoes<'_, '_> {
    /// Every committed torpedo hostile to the player ship, in query order.
    /// With no player ship, hostility is judged against a ship on no side.
    pub fn entities(&self) -> Vec<Entity> {
        let player = match self.player.single() {
            Ok((entity, allegiance)) => ship_party(entity, Some(allegiance), &self.terms),
            Err(_) => HostilityParty {
                entity: Entity::PLACEHOLDER,
                allegiance: None,
                retaliation: None,
                civilization: None,
            },
        };
        self.torpedoes
            .iter()
            .filter_map(|(torpedo, allegiance, owner)| {
                let threat = projectile_party(torpedo, allegiance, owner, &self.terms);
                (ship_hostility(player, threat) == HostilityType::Hostile).then_some(torpedo)
            })
            .collect()
    }
}

/// The arrow tint for a tracked entity.
fn arrow_color(kind: EdgeIndicatorKind) -> Color {
    match kind {
        EdgeIndicatorKind::Lock => LOCK_COLOR,
        EdgeIndicatorKind::Torpedo => TORPEDO_COLOR,
        EdgeIndicatorKind::Candidate => CANDIDATE_COLOR,
    }
}

/// Keep exactly one indicator per tracked entity, tinted by kind. The same
/// reconcile shape as the component markers and candidate brackets: the
/// tracked set churns freely (lock moves, torpedoes commit and die,
/// candidates come and go), one idempotent pass covers every ordering. A
/// kind change (a candidate becomes the lock) respawns the indicator - it
/// is a different pointer, and lock switches are rare enough that the churn
/// is irrelevant.
#[expect(
    clippy::type_complexity,
    reason = "one query per indicated entity kind"
)]
fn sync_edge_indicators(
    mut commands: Commands,
    q_layer: Query<Entity, With<EdgeIndicatorsHudMarker>>,
    q_player: Query<
        (Option<&CombatLock>, Option<&ThreatContacts>),
        (With<PlayerSpaceshipMarker>, With<Allegiance>),
    >,
    torpedoes: HostileTorpedoes,
    q_indicators: Query<
        (Entity, &EdgeIndicatorTarget, &EdgeIndicatorKind),
        With<EdgeIndicatorMarker>,
    >,
    q_children: Query<&Children>,
) {
    let Ok(layer) = q_layer.single() else {
        // No layer means no player HUD; its despawn removed the indicators.
        return;
    };
    let (lock, threats) = q_player.single().unwrap_or((None, None));
    let empty = Vec::new();
    let wanted = tracked_entities(
        lock.and_then(|lock| lock.0),
        threats.map(|threats| &threats.entries).unwrap_or(&empty),
        torpedoes.entities().into_iter(),
    );

    // Despawn indicators whose entity dropped out or whose kind changed.
    for (indicator, target, kind) in &q_indicators {
        let keep = wanted
            .iter()
            .any(|&(entity, want)| entity == **target && want == *kind);
        if !keep {
            commands.entity(indicator).despawn();
        }
    }

    // Spawn indicators for tracked entities that have none yet, and keep the
    // layer's children in `wanted` order. Spawn order is history: a Load
    // spawns them in another order, and a later sibling draws over an earlier
    // one where two pointers overlap at the edge.
    let mut ordered = Vec::with_capacity(wanted.len());
    for &(entity, kind) in &wanted {
        let existing = q_indicators
            .iter()
            .find(|(_, target, have)| ***target == entity && **have == kind)
            .map(|(indicator, ..)| indicator);
        ordered.push(existing.unwrap_or_else(|| {
            commands
                .spawn((
                    edge_indicator(entity, kind, arrow_color(kind)),
                    ChildOf(layer),
                ))
                .id()
        }));
    }
    let in_order = q_children
        .get(layer)
        .is_ok_and(|children| children.iter().eq(ordered.iter().copied()));
    if !in_order {
        commands.entity(layer).replace_children(&ordered);
    }
}

/// One edge cue per target: a target with an objective chip yields its edge
/// pointer to the chip ([`ScreenIndicatorYieldedMarker`]). Out of view the
/// full gold chip leads from the screen edge, so the red arrow, its distance
/// label and the room they took in the label fit stand down. In view the
/// pointer draws nothing either way. Both indicators test the target's own
/// projection, so the chip leads on exactly the frames the arrow would show.
fn yield_edge_pointers_to_objective_chips(
    mut commands: Commands,
    q_chips: Query<&AnchoredChipTarget, With<ObjectiveMarkerChipHudMarker>>,
    q_indicators: Query<
        (
            Entity,
            &EdgeIndicatorTarget,
            Has<ScreenIndicatorYieldedMarker>,
        ),
        With<EdgeIndicatorMarker>,
    >,
) {
    for (indicator, target, yielded) in &q_indicators {
        let led = q_chips.iter().any(|chip| **chip == **target);
        match (led, yielded) {
            (true, false) => {
                commands
                    .entity(indicator)
                    .insert(ScreenIndicatorYieldedMarker);
            }
            (false, true) => {
                commands
                    .entity(indicator)
                    .remove::<ScreenIndicatorYieldedMarker>();
            }
            _ => {}
        }
    }
}

/// Fill each indicator's distance label and mirror the arrow's visibility
/// onto it, so the label shows exactly while the arrow is clamped to an
/// edge. The widget owns the ARROW's visibility (Inherited while clamped,
/// Hidden on-screen); the label follows it, and its text is the straight-
/// line distance from the player ship, `{:.0}m`.
#[expect(
    clippy::type_complexity,
    reason = "disjoint arrow/label queries need explicit Without filters"
)]
fn update_edge_labels(
    q_player: Query<&GlobalTransform, With<PlayerSpaceshipMarker>>,
    q_indicators: Query<(&EdgeIndicatorTarget, &Children), With<EdgeIndicatorMarker>>,
    q_transform: Query<&GlobalTransform>,
    q_arrow: Query<
        &Visibility,
        (
            With<ScreenIndicatorArrowMarker>,
            Without<EdgeIndicatorLabelMarker>,
        ),
    >,
    mut q_label: Query<
        (&mut Text, &mut Visibility),
        (
            With<EdgeIndicatorLabelMarker>,
            Without<ScreenIndicatorArrowMarker>,
        ),
    >,
) {
    let Ok(player) = q_player.single() else {
        return;
    };

    for (target, children) in &q_indicators {
        let arrow_shown = children
            .iter()
            .filter_map(|child| q_arrow.get(child).ok())
            .any(|visibility| *visibility != Visibility::Hidden);

        for child in children.iter() {
            let Ok((mut text, mut visibility)) = q_label.get_mut(child) else {
                continue;
            };
            if !arrow_shown {
                visibility.set_if_neq(Visibility::Hidden);
                continue;
            }
            let next = q_transform
                .get(**target)
                .map(|transform| {
                    let distance = transform.translation().distance(player.translation());
                    nova_ui::units::distance(Meters::from_engine(distance))
                })
                .unwrap_or_default();
            if **text != next {
                **text = next;
            }
            visibility.set_if_neq(Visibility::Inherited);
        }
    }
}
