//! Nav beacon HUD chips: one screen-projected chip per [`BeaconMarker`]
//! entity - the beacon's label plus live distance to the player ship - with
//! the indicator widget's `ClampToEdge` path, so an off-screen beacon's chip
//! pins to the viewport edge and its chevron points at it. The chip IS the
//! game's direction-to-objective cue; the scenario only spawns a beacon and
//! the HUD does the rest.
//!
//! The chip SHAPE - layer, pill, label leaf, chevron, despawn and the
//! label-plus-distance walk - is [`anchored_chip`](super::anchored_chip)'s.
//! What is the beacon's own lives here: its cyan-phosphor tone and geometry,
//! and the one-entity-one-chip hand-off to an objective marker.
//!
//! A beacon with an empty label is a light and nothing more: it gets no chip. A
//! path of many beacons marks only the one to fly to, with an objective marker.
//!
//! Chrome tier: beacons are guidance, not flight instruments.

use bevy::prelude::*;
use nova_gameplay::prelude::*;
use nova_ui::{
    hud::{ChipText, ChipTone},
    widget::metrics,
};

use super::{anchored_chip::prelude::*, screen_indicator::prelude::*, NAV_CYAN};

/// The beacon chip layer marker and `BeaconChipsHudPlugin`.
pub mod prelude {
    pub use super::{BeaconChipHudMarker, BeaconChipsHudPlugin};
}

/// How the chip stands off the beacon so the label never sits on the orb.
///
/// A beacon publishes no visible collider, because its only collider is the
/// trigger sphere, so the clearance falls back to its authored `BodyRadius`:
/// a 50 m marker gets the chip pushed clear of the orb instead of printed
/// across it. The floor keeps the chip above the radar box round a far beacon.
pub(crate) const CHIP_CLEARANCE: ScreenIndicatorClearance = ScreenIndicatorClearance {
    direction: Vec2::NEG_Y,
    gap_px: 12.0,
    min_px: 42.0,
};

/// The beacon chip's chevron: the shared arrow language at beacon scale, in
/// nav cyan.
const CHEVRON: AnchoredChipChevron = AnchoredChipChevron {
    arrow_px: 16.0,
    stroke_len_px: 11.0,
    stroke_thick_px: 2.0,
    color: NAV_CYAN,
};

/// Marker for one beacon chip layer (one per beacon). The family tag: every
/// shared chip system is gated on it, so a query that walks into a beacon chip
/// can never reach an objective marker's.
#[derive(Component, Debug, Clone, Reflect)]
pub struct BeaconChipHudMarker;

impl AnchoredChipLabelSource for BeaconLabel {
    fn chip_label(&self) -> &str {
        &self.0
    }
}

/// UI bundle for one beacon's chip layer. `suppressed` spawns the chip
/// already yielded (anchor None) for a beacon that carries an objective
/// marker at chip-spawn time, so no ordering of marker-attach vs
/// chip-spawn can leave two chips on one target.
fn beacon_chip_hud(beacon: Entity, suppressed: bool) -> impl Bundle {
    (
        Name::new("BeaconChipHUD"),
        BeaconChipHudMarker,
        anchored_chip_layer(beacon),
        children![(
            Name::new("BeaconChipUI"),
            anchored_chip_node(
                (!suppressed).then_some(beacon),
                ChipTone::Readout,
                CHIP_CLEARANCE,
                ScreenLabelType::Beacon,
            ),
            children![
                (
                    Name::new("BeaconChipLabel"),
                    anchored_chip_label(
                        metrics::TEXT_CHIP,
                        Color::NONE,
                        ChipText::value(ChipTone::Readout),
                    ),
                ),
                (
                    Name::new("BeaconChipArrow"),
                    anchored_chip_chevron(CHEVRON, ()),
                ),
            ],
        )],
    )
}

/// Draws one screen-projected, edge-clamping chip per [`BeaconMarker`]
/// (label + live distance), yielding the chip to an objective marker when one
/// shares the beacon (Chrome tier).
/// Registers [`BeaconMarker`]/[`BeaconLabel`], adds the spawn/despawn and
/// suppress/restore observers, and runs the shared label updater in Update
/// within [`super::NovaHudSystems`].
#[derive(Default)]
pub struct BeaconChipsHudPlugin;

impl Plugin for BeaconChipsHudPlugin {
    fn build(&self, app: &mut App) {
        trace!("BeaconChipsHudPlugin: build");

        app.register_type::<BeaconMarker>();
        app.register_type::<BeaconLabel>();

        app.add_observer(setup_beacon_chip);
        app.add_observer(despawn_anchored_chips::<BeaconMarker, BeaconChipHudMarker>);
        app.add_observer(suppress_marked_beacon_chip);
        app.add_observer(restore_unmarked_beacon_chip);
        app.add_systems(
            Update,
            // The name is a component of its own beside the tag, so the label
            // source is gated on the tag explicitly.
            update_anchored_chip_labels::<BeaconChipHudMarker, BeaconLabel, With<BeaconMarker>>
                .in_set(super::NovaHudSystems),
        );
    }
}

/// Every beacon with a name grows its chip the moment it spawns - already
/// yielded if the beacon is somehow marked first (see [`beacon_chip_hud`]).
fn setup_beacon_chip(
    add: On<Add<BeaconMarker>>,
    q_marked: Query<(), With<ObjectiveMarkerTarget>>,
    q_label: Query<&BeaconLabel>,
    mut commands: Commands,
) {
    let beacon = add.entity;
    if q_label.get(beacon).is_ok_and(|label| label.0.is_empty()) {
        return;
    }
    let suppressed = q_marked.get(beacon).is_ok();
    trace!(
        "setup_beacon_chip: beacon {:?} (suppressed {})",
        beacon,
        suppressed
    );
    commands.spawn(beacon_chip_hud(beacon, suppressed));
}

/// One entity, one chip: while a beacon carries [`ObjectiveMarkerTarget`]
/// its gold marker chip supersedes the cyan beacon chip - two clamped chips
/// on the same target would jitter over each other at the screen edge.
/// Suppression goes through the anchor (the
/// widget's established hide channel, same as the verb cues): None hides
/// the chip, restoring the entity anchor revives it on detach. Observers,
/// not a polled system, so the hand-off lands in the SAME command flush as
/// the marker insert/removal - a polled pass left a schedule-tie-break
/// frame with two chips (or none) at the edge.
///
/// The pill node marker is shared with every other chip family, so the layer
/// query is what keeps this to beacon chips.
fn set_beacon_chip_anchor(
    beacon: Entity,
    wanted: Option<ScreenIndicatorAnchorKind>,
    q_chips: &Query<&AnchoredChipTarget, With<BeaconChipHudMarker>>,
    q_anchors: &mut Query<(&mut ScreenIndicatorAnchor, &ChildOf), With<AnchoredChipNodeMarker>>,
) {
    for (mut anchor, ChildOf(layer)) in q_anchors {
        let Ok(target) = q_chips.get(*layer) else {
            continue;
        };
        if **target == beacon && **anchor != wanted {
            **anchor = wanted;
        }
    }
}

/// A marker landing on a beacon hands the chip slot to the gold marker.
fn suppress_marked_beacon_chip(
    add: On<Add<ObjectiveMarkerTarget>>,
    q_beacon: Query<(), With<BeaconMarker>>,
    q_chips: Query<&AnchoredChipTarget, With<BeaconChipHudMarker>>,
    mut q_anchors: Query<(&mut ScreenIndicatorAnchor, &ChildOf), With<AnchoredChipNodeMarker>>,
) {
    if q_beacon.get(add.entity).is_err() {
        return;
    }
    set_beacon_chip_anchor(add.entity, None, &q_chips, &mut q_anchors);
}

/// Detaching the marker (explicitly or by despawn - in which case the chip
/// is dying too and the write is moot) revives the beacon chip.
fn restore_unmarked_beacon_chip(
    remove: On<Remove<ObjectiveMarkerTarget>>,
    q_beacon: Query<(), With<BeaconMarker>>,
    q_chips: Query<&AnchoredChipTarget, With<BeaconChipHudMarker>>,
    mut q_anchors: Query<(&mut ScreenIndicatorAnchor, &ChildOf), With<AnchoredChipNodeMarker>>,
) {
    if q_beacon.get(remove.entity).is_err() {
        return;
    }
    set_beacon_chip_anchor(
        remove.entity,
        Some(ScreenIndicatorAnchorKind::Entity(remove.entity)),
        &q_chips,
        &mut q_anchors,
    );
}
