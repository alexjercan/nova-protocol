//! The torpedo-lock reticle: a screen-projected indicator on the entity the
//! player's aim-assist currently locks (the ship-root `CombatLock`), with the
//! focus meter under it while the dwell charges. The lock's facts (name,
//! status, hull, range, closing speed, TTI) live on the target inset's lock
//! lines, not here.
//!
//! A thin consumer of the [`screen_indicator`](mod@super::screen_indicator)
//! widget: the widget owns projection, sizing and visibility; this module
//! spawns the reticle and drives its anchor from the lock.

use bevy::prelude::*;
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;
use nova_ui::{theme::combat, widget::metrics};

use crate::{lock_crosshairs::lock_bracket, prelude::*};

/// Minimum on-screen size (px) of the target reticle. This is its historical
/// fixed size: the reticle grows to match larger targets but never shrinks
/// below this, so small or distant targets still show a clearly visible,
/// clickable marker.
const MIN_RETICLE_PX: f32 = 32.0;

/// Peak scale and full cycle of the reticle's firing pulse - demo 2's
/// `retpulse 0.28s ... alternate`, which is a 0.56 s there-and-back.
const RETICLE_FIRING_PULSE: f32 = 1.12;
const RETICLE_PULSE_PERIOD_SECS: f32 = 0.56;

/// Focus meter size (px): a thin underline below the reticle that fills
/// while the focus dwell accumulates (the component-lock arc).
const FOCUS_METER_SIZE: Vec2 = Vec2::new(48.0, 4.0);

/// Focus meter backdrop.
const FOCUS_METER_BACKDROP: Color = nova_ui::theme::semantic::BACKDROP;

/// Focus meter fill: hot-metal red, matching the component markers it
/// unlocks.
const FOCUS_METER_COLOR: Color = combat::at(combat::LOCK, 0.9);

/// The combat reticle is ALWAYS combat-red: the on-object lock language is
/// purely slot-colored - red bracket = combat lock, white bracket = travel
/// lock. This retires the relation tint and the reticle's four armed corner
/// pips: a visible combat reticle already IMPLIES weapons-hot (lock => hot,
/// the safety truth table).
const RETICLE_COMBAT_COLOR: Color = nova_ui::theme::semantic::THREAT;

/// The `torpedo_target_hud` spawner, its config, the reticle and focus-meter
/// markers, and `TorpedoTargetHudPlugin`.
pub mod prelude {
    pub use super::{
        torpedo_target_hud, TorpedoTargetFocusFillMarker, TorpedoTargetFocusMeterMarker,
        TorpedoTargetHudConfig, TorpedoTargetHudMarker, TorpedoTargetHudPlugin,
        TorpedoTargetReticleMarker,
    };
}

/// Marker for the full-screen reticle layer (the root the HUD setup spawns).
#[derive(Component, Debug, Clone, Reflect)]
pub struct TorpedoTargetHudMarker;

/// Marker for the reticle indicator node itself.
#[derive(Component, Debug, Clone, Reflect)]
pub struct TorpedoTargetReticleMarker;

/// Marker for the focus meter backdrop below the reticle.
#[derive(Component, Debug, Clone, Reflect)]
pub struct TorpedoTargetFocusMeterMarker;

/// Marker for the focus meter fill node (width = focus fraction).
#[derive(Component, Debug, Clone, Reflect)]
pub struct TorpedoTargetFocusFillMarker;

/// Spawn-time settings for a [`torpedo_target_hud`] reticle: the target sprite
/// the combat reticle draws. Not a component - consumed by
/// [`torpedo_target_hud`].
#[derive(Clone, Debug, Default)]
pub struct TorpedoTargetHudConfig {
    /// The reticle sprite the combat lock draws.
    pub target_sprite: Handle<Image>,
}

/// UI bundle for the torpedo-lock reticle: a full-screen click-through layer
/// whose child is a screen-projected indicator sized to the locked target's
/// on-screen extent, carrying the focus meter under it.
pub fn torpedo_target_hud(config: TorpedoTargetHudConfig) -> impl Bundle {
    trace!("torpedo_target_hud: config {:?}", config);

    (
        Name::new("TorpedoTargetHUD"),
        TorpedoTargetHudMarker,
        screen_indicator_layer(),
        children![(
            Name::new("TorpedoTargetReticle"),
            TorpedoTargetReticleMarker,
            screen_indicator(ScreenIndicatorConfig {
                anchor: None,
                size: ScreenIndicatorSize::ApparentSize {
                    min_px: MIN_RETICLE_PX,
                    // The travel crosshair rides the same anchors at 1.35;
                    // the combat reticle tracks true apparent size so the
                    // pair stays concentric.
                    scale: 1.0,
                },
                offset: Vec2::ZERO,
                offscreen: ScreenIndicatorOffscreen::Hide,
            }),
            lock_bracket(config.target_sprite, RETICLE_COMBAT_COLOR),
            // Pulses while the trigger is down (demo 2's `retpulse`).
            HudEmphasis::pulse(RETICLE_FIRING_PULSE, RETICLE_PULSE_PERIOD_SECS),
            HudEmphasisKey("torpedo_reticle".to_string()),
            children![(
                Name::new("TorpedoTargetFocusMeter"),
                TorpedoTargetFocusMeterMarker,
                Node {
                    position_type: PositionType::Absolute,
                    // Centered under the reticle, tracking its scaled edge
                    // via UI layout.
                    top: Val::Percent(100.0),
                    left: Val::Percent(50.0),
                    margin: UiRect {
                        left: Val::Px(-FOCUS_METER_SIZE.x / 2.0),
                        top: Val::Px(metrics::GAP_S),
                        ..default()
                    },
                    width: Val::Px(FOCUS_METER_SIZE.x),
                    height: Val::Px(FOCUS_METER_SIZE.y),
                    ..default()
                },
                BackgroundColor(FOCUS_METER_BACKDROP),
                Pickable::IGNORE,
                Visibility::Hidden,
                children![(
                    Name::new("TorpedoTargetFocusFill"),
                    TorpedoTargetFocusFillMarker,
                    Node {
                        width: Val::Percent(0.0),
                        height: Val::Percent(100.0),
                        ..default()
                    },
                    BackgroundColor(FOCUS_METER_COLOR),
                    Pickable::IGNORE,
                )],
            )],
        )],
    )
}

/// Drives the combat-lock reticle: anchors it to the current [`CombatLock`]
/// target, fills its focus meter and pulses it while the trigger is down.
/// Adds `drive_reticle_anchor`, `update_focus_meter` and
/// `pulse_reticle_while_firing` in Update within [`super::NovaHudSystems`].
#[derive(Default)]
pub struct TorpedoTargetHudPlugin;

impl Plugin for TorpedoTargetHudPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (
                drive_reticle_anchor,
                update_focus_meter,
                pulse_reticle_while_firing,
            )
                .in_set(super::NovaHudSystems),
        );
    }
}

/// The reticle pulses while the trigger is actually down.
fn pulse_reticle_while_firing(
    situations: Res<HudSituations>,
    mut q_reticle: Query<&mut HudEmphasis, With<TorpedoTargetReticleMarker>>,
) {
    for mut emphasis in &mut q_reticle {
        emphasis.set_held(situations.firing);
    }
}

/// Point the reticle indicator at the current lock; `None` (no lock) hides it
/// via the widget's anchor handling.
fn drive_reticle_anchor(
    q_player: Query<&CombatLock, With<PlayerSpaceshipMarker>>,
    mut q_reticle: Query<&mut ScreenIndicatorAnchor, With<TorpedoTargetReticleMarker>>,
) {
    let lock = q_player.iter().next().and_then(|lock| lock.0);
    for mut anchor in &mut q_reticle {
        **anchor = lock.map(ScreenIndicatorAnchorKind::Entity);
    }
}

/// Drive the focus meter: visible with a partial fill while a lock is held
/// and the dwell is still accumulating, gone before a lock exists and once
/// focus completes (the component markers appearing is the completion
/// signal).
fn update_focus_meter(
    q_player: Query<(&CombatLock, &LockFocus), With<PlayerSpaceshipMarker>>,
    mut q_meter: Query<&mut Visibility, With<TorpedoTargetFocusMeterMarker>>,
    mut q_fill: Query<&mut Node, With<TorpedoTargetFocusFillMarker>>,
) {
    let fraction = q_player.iter().next().and_then(|(lock, focus)| {
        matches!(lock.0, Some(target) if focus.target == Some(target) && !focus.focused_on(target))
            .then(|| focus.fraction())
    });
    let filling = fraction.is_some();

    for mut visibility in &mut q_meter {
        visibility.set_if_neq(if filling {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    if let Some(fraction) = fraction {
        let width = Val::Percent(fraction * 100.0);
        for mut node in &mut q_fill {
            if node.width != width {
                node.width = width;
            }
        }
    }
}
