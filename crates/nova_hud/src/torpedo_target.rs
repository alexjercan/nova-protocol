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

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;

    use super::*;

    #[test]
    fn torpedo_target_hud_spawns_the_reticle_indicator() {
        let mut world = World::new();
        let layer = world
            .spawn(torpedo_target_hud(TorpedoTargetHudConfig::default()))
            .id();

        let children = world
            .entity(layer)
            .get::<Children>()
            .expect("layer has the reticle child");
        assert_eq!(children.len(), 1);
        let reticle = world.entity(children[0]);
        assert!(reticle.contains::<TorpedoTargetReticleMarker>());
        assert!(reticle.contains::<ScreenIndicatorMarker>());
        assert_eq!(
            **reticle.get::<ScreenIndicatorAnchor>().unwrap(),
            None,
            "the reticle starts unanchored (hidden) until a lock exists"
        );
    }

    #[test]
    fn reticle_anchor_follows_the_combat_lock() {
        let mut world = World::new();
        let player = world.spawn((PlayerSpaceshipMarker, CombatLock(None))).id();
        let reticle = world
            .spawn((
                TorpedoTargetReticleMarker,
                screen_indicator(ScreenIndicatorConfig::default()),
            ))
            .id();

        world.run_system_once(drive_reticle_anchor).unwrap();
        assert_eq!(
            **world
                .entity(reticle)
                .get::<ScreenIndicatorAnchor>()
                .unwrap(),
            None
        );

        let target = world.spawn_empty().id();
        world.get_mut::<CombatLock>(player).unwrap().0 = Some(target);
        world.run_system_once(drive_reticle_anchor).unwrap();
        assert_eq!(
            **world
                .entity(reticle)
                .get::<ScreenIndicatorAnchor>()
                .unwrap(),
            Some(ScreenIndicatorAnchorKind::Entity(target))
        );

        world.get_mut::<CombatLock>(player).unwrap().0 = None;
        world.run_system_once(drive_reticle_anchor).unwrap();
        assert_eq!(
            **world
                .entity(reticle)
                .get::<ScreenIndicatorAnchor>()
                .unwrap(),
            None,
            "dropping the lock clears the anchor so the widget hides the reticle"
        );
    }

    // -- focus meter --

    fn meter_state(world: &mut World) -> (Visibility, Val) {
        let visibility = *world
            .query_filtered::<&Visibility, With<TorpedoTargetFocusMeterMarker>>()
            .iter(world)
            .next()
            .expect("meter exists");
        let width = world
            .query_filtered::<&Node, With<TorpedoTargetFocusFillMarker>>()
            .iter(world)
            .next()
            .expect("fill exists")
            .width;
        (visibility, width)
    }

    #[test]
    fn focus_meter_fills_while_the_dwell_accumulates() {
        let mut world = World::new();
        world.spawn(torpedo_target_hud(TorpedoTargetHudConfig::default()));
        let target = world.spawn_empty().id();
        let player = world
            .spawn((
                PlayerSpaceshipMarker,
                CombatLock(Some(target)),
                LockFocus::default(),
            ))
            .id();
        // Halfway through the dwell: drive through the public API by finding
        // the seconds that yield fraction 0.5.
        {
            let mut focus = world.get_mut::<LockFocus>(player).unwrap();
            focus.target = Some(target);
            let mut lo = 0.0_f32;
            let mut hi = 60.0_f32;
            for _ in 0..40 {
                let mid = (lo + hi) / 2.0;
                focus.seconds = mid;
                if focus.fraction() < 0.5 {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
        }

        world.run_system_once(update_focus_meter).unwrap();

        let (visibility, width) = meter_state(&mut world);
        assert_eq!(visibility, Visibility::Inherited);
        match width {
            Val::Percent(percent) => {
                assert!((percent - 50.0).abs() < 1.0, "width {percent}")
            }
            other => panic!("expected Val::Percent, got {other:?}"),
        }
    }

    #[test]
    fn focus_meter_hides_without_a_lock_and_once_focused() {
        let mut world = World::new();
        world.spawn(torpedo_target_hud(TorpedoTargetHudConfig::default()));
        let player = world
            .spawn((
                PlayerSpaceshipMarker,
                CombatLock(None),
                LockFocus::default(),
            ))
            .id();

        world.run_system_once(update_focus_meter).unwrap();
        assert_eq!(meter_state(&mut world).0, Visibility::Hidden);

        // Focused: the meter yields to the component markers.
        let target = world.spawn_empty().id();
        world.get_mut::<CombatLock>(player).unwrap().0 = Some(target);
        *world.get_mut::<LockFocus>(player).unwrap() = LockFocus {
            target: Some(target),
            seconds: f32::MAX,
        };
        world.run_system_once(update_focus_meter).unwrap();
        assert_eq!(meter_state(&mut world).0, Visibility::Hidden);
    }

    // -- reticle slot color --

    #[test]
    fn the_reticle_is_always_combat_red() {
        // The on-object lock language is slot-colored: red bracket = combat
        // lock, white bracket = travel lock. No relation tint - the red is
        // baked into the bundle; this pins the contract so a re-added tint
        // system shows up as a failing diff here. Nothing moves the reticle
        // colour per frame any more: the lock has no clock to wind down.
        let mut world = World::new();
        world.spawn(torpedo_target_hud(TorpedoTargetHudConfig::default()));
        let color = world
            .query_filtered::<&ImageNode, With<TorpedoTargetReticleMarker>>()
            .iter(&world)
            .next()
            .expect("reticle exists")
            .color;
        assert_eq!(color, RETICLE_COMBAT_COLOR);
    }

    /// The reticle pulses with the TRIGGER (firing), not with the safety.
    #[test]
    fn the_reticle_pulses_with_the_trigger_and_not_the_safety() {
        let mut world = World::new();
        world.init_resource::<HudSituations>();
        world.spawn(torpedo_target_hud(TorpedoTargetHudConfig::default()));

        let held = |world: &mut World| {
            world
                .query_filtered::<&HudEmphasis, With<TorpedoTargetReticleMarker>>()
                .iter(world)
                .next()
                .expect("the reticle exists")
                .held()
        };

        world.resource_mut::<HudSituations>().weapons_hot = true;
        world.run_system_once(pulse_reticle_while_firing).unwrap();
        assert!(
            !held(&mut world),
            "hot but not shooting: the reticle is steady"
        );

        world.resource_mut::<HudSituations>().firing = true;
        world.run_system_once(pulse_reticle_while_firing).unwrap();
        assert!(held(&mut world), "trigger down: the reticle pulses");

        world.resource_mut::<HudSituations>().firing = false;
        world.run_system_once(pulse_reticle_while_firing).unwrap();
        assert!(!held(&mut world), "trigger released: the pulse stops");
    }
}
