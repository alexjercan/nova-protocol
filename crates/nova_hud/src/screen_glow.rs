//! A glow over the screen: a scenario's alert around the edge, or the band of
//! a scan that sweeps across.
//!
//! A scenario's `ScreenEffect` action posts it, and the event-world sync
//! (nova_scenario) writes [`ScreenGlow`] here with the effect's age on the
//! scenario's own pause-frozen clock. The glow fades out at the end of its time
//! and covers no words: it draws under the HUD and the black bars of an intro
//! card.
//!
//! Untagged by `HudTier`, so the player's own HUD toggle cannot delete a shot's
//! alert while the shot keeps running.

use std::f32::consts::PI;

use bevy::prelude::*;
use nova_ui::prelude::*;

/// The `ScreenGlow` resource and the glow it holds.
pub mod prelude {
    pub use super::{GlowShapeType, LiveGlow, ScreenGlow};
}

/// Where a glow is on the screen, and how it moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlowShapeType {
    /// Around the edge, stronger and weaker once a pulse. The middle of the
    /// screen stays clear.
    Edge,
    /// A thin band with a soft trail that crosses from left to right once a
    /// pulse.
    Sweep,
}

/// One posted glow, as the HUD needs it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LiveGlow {
    /// Where it is and how it moves.
    pub shape: GlowShapeType,
    /// Its color. The alpha scales the strength.
    pub color: Color,
    /// How strong a pulse is at its peak, `0..=1`.
    pub intensity: f32,
    /// How many times it pulses, or crosses the screen, in `seconds`.
    pub pulses: u32,
    /// Seconds since it was posted, on the scenario's pause-frozen clock.
    pub age: f32,
    /// The authored time, fades included.
    pub seconds: f32,
}

/// The glow on screen right now, or `None`.
///
/// Written by nova_scenario's event-world sync, for the reason
/// [`CinematicTitle`](crate::prelude::CinematicTitle) is.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct ScreenGlow {
    /// The live glow.
    pub glow: Option<LiveGlow>,
}

/// Marker for the full-screen node that draws the glow.
#[derive(Component, Debug)]
pub(crate) struct ScreenGlowMarker;

/// Seconds the glow takes to come up.
const RISE_SECS: f32 = 0.2;
/// Seconds the glow takes to leave, at the end of its authored time.
const FADE_SECS: f32 = 0.6;
/// What is left of the glow between two pulses, as a share of the peak.
const REST_SHARE: f32 = 0.25;
/// How far the glow reaches in from each edge, in percent of the screen height.
const REACH_VH: f32 = 26.0;
/// How long the trail behind a sweep is, in percent of the screen width.
const TRAIL_WIDTH: f32 = 30.0;
/// The share of a pulse in which the band crosses. The rest is a dark pause.
const CROSS_SHARE: f32 = 0.8;

/// The glow around the edge of the screen.
pub struct ScreenGlowPlugin;

impl Plugin for ScreenGlowPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ScreenGlow>();
        app.add_systems(Startup, spawn_screen_glow);
        app.add_systems(
            Update,
            draw_screen_glow
                .run_if(resource_changed::<ScreenGlow>)
                .in_set(super::NovaHudSystems),
        );
    }
}

pub(crate) fn spawn_screen_glow(mut commands: Commands) {
    commands.spawn((
        Name::new("ScreenGlow"),
        ScreenGlowMarker,
        GlobalZIndex(HUD_BACK_Z),
        Visibility::Hidden,
        BackgroundGradient::default(),
        Node {
            position_type: PositionType::Absolute,
            top: px(0),
            left: px(0),
            width: percent(100),
            height: percent(100),
            ..default()
        },
        // The whole screen, and never in the way of a click.
        Pickable::IGNORE,
    ));
}

/// How many pulses have passed at this point in the glow's life.
#[expect(clippy::cast_precision_loss, reason = "a small count, for a wave")]
fn pulses_passed(glow: &LiveGlow) -> f32 {
    glow.pulses as f32 * glow.age / glow.seconds
}

/// How strongly the glow draws at this point in its life, `0..=1`.
fn glow_strength(glow: &LiveGlow) -> f32 {
    if glow.age < 0.0 || glow.age >= glow.seconds {
        return 0.0;
    }
    let rise = (glow.age / RISE_SECS).min(1.0);
    let fade = ((glow.seconds - glow.age) / FADE_SECS).min(1.0);
    let beat = match glow.shape {
        GlowShapeType::Edge => {
            REST_SHARE + (1.0 - REST_SHARE) * (PI * pulses_passed(glow)).sin().powi(2)
        }
        // It comes and goes by where it is.
        GlowShapeType::Sweep => 1.0,
    };
    glow.intensity * rise * fade * beat
}

/// Where the front of a sweep is, in percent of the screen width: from the left
/// edge until its trail has left on the right.
fn sweep_front(glow: &LiveGlow) -> f32 {
    let across = (pulses_passed(glow).fract() / CROSS_SHARE).min(1.0);
    across * (100.0 + TRAIL_WIDTH)
}

/// A bright line at `front` with a soft trail behind it.
fn sweep_band(color: Color, strength: f32, front: f32) -> BackgroundGradient {
    let at = |share: f32, behind: f32| {
        ColorStop::new(
            color.with_alpha(color.alpha() * strength * share),
            Val::Percent(front - behind),
        )
    };
    BackgroundGradient(vec![LinearGradient::new(
        LinearGradient::TO_RIGHT,
        vec![
            at(0.0, TRAIL_WIDTH),
            at(0.03, TRAIL_WIDTH * 0.5),
            at(0.12, TRAIL_WIDTH * 0.15),
            at(0.3, 0.5),
            at(1.0, 0.3),
            at(1.0, 0.1),
            at(0.0, 0.0),
        ],
    )
    .in_color_space(InterpolationColorSpace::Srgba)
    .into()])
}

/// One soft band along each edge. Where two meet, the corner glows more.
fn edge_bands(color: Color, strength: f32) -> BackgroundGradient {
    let at = |share: f32, vh: f32| {
        ColorStop::new(
            color.with_alpha(color.alpha() * strength * share),
            Val::Vh(vh),
        )
    };
    BackgroundGradient(
        [
            LinearGradient::TO_BOTTOM,
            LinearGradient::TO_TOP,
            LinearGradient::TO_LEFT,
            LinearGradient::TO_RIGHT,
        ]
        .into_iter()
        .map(|angle| {
            LinearGradient::new(
                angle,
                // The UI blends in linear light, where a small share still
                // looks bright over dark space: the shares fall fast, or the
                // bands end in a hard box.
                vec![
                    at(1.0, 0.0),
                    at(0.35, REACH_VH * 0.18),
                    at(0.1, REACH_VH * 0.4),
                    at(0.02, REACH_VH * 0.7),
                    at(0.0, REACH_VH),
                ],
            )
            .in_color_space(InterpolationColorSpace::Srgba)
            .into()
        })
        .collect(),
    )
}

fn draw_screen_glow(
    glow: Res<ScreenGlow>,
    mut q_root: Query<(&mut Visibility, &mut BackgroundGradient), With<ScreenGlowMarker>>,
) {
    for (mut visibility, mut gradient) in &mut q_root {
        let Some(glow) = &glow.glow else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        visibility.set_if_neq(Visibility::Inherited);
        let strength = glow_strength(glow);
        *gradient = match glow.shape {
            GlowShapeType::Edge => edge_bands(glow.color, strength),
            GlowShapeType::Sweep => sweep_band(glow.color, strength, sweep_front(glow)),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(age: f32) -> f32 {
        glow_strength(&LiveGlow {
            shape: GlowShapeType::Edge,
            color: Color::WHITE,
            intensity: 0.8,
            pulses: 4,
            age,
            seconds: 4.0,
        })
    }

    #[test]
    fn a_glow_peaks_once_a_pulse_and_ends_dark() {
        assert_eq!(at(0.0), 0.0);
        for beat in [0.5, 1.5, 2.5] {
            assert!((at(beat) - 0.8).abs() < 1e-4, "the peak at {beat} s");
            assert!(at(beat + 0.5) < 0.8 * 0.3, "the rest after {beat} s");
        }
        assert!(at(3.99) < 0.02, "it fades out before it leaves");
        assert_eq!(at(4.0), 0.0);
    }

    #[test]
    fn a_sweep_crosses_the_whole_screen_once_a_pulse() {
        let front = |age: f32| {
            sweep_front(&LiveGlow {
                shape: GlowShapeType::Sweep,
                color: Color::WHITE,
                intensity: 0.8,
                pulses: 2,
                age,
                seconds: 4.0,
            })
        };
        for start in [0.0, 2.0] {
            assert_eq!(front(start), 0.0);
            assert!(front(start + 0.5) < front(start + 1.0));
            let trail = front(start + 1.9) - TRAIL_WIDTH;
            assert!(trail >= 100.0 - 1e-3, "the trail is gone before the next");
        }
    }

    #[test]
    fn the_node_shows_only_while_a_glow_is_posted() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, ScreenGlowPlugin));
        app.update();
        let shown = |app: &mut App| {
            let mut roots = app
                .world_mut()
                .query_filtered::<&Visibility, With<ScreenGlowMarker>>();
            *roots.single(app.world()).unwrap() == Visibility::Inherited
        };
        assert!(!shown(&mut app));
        app.world_mut().resource_mut::<ScreenGlow>().glow = Some(LiveGlow {
            shape: GlowShapeType::Edge,
            color: Color::WHITE,
            intensity: 1.0,
            pulses: 1,
            age: 0.5,
            seconds: 1.0,
        });
        app.update();
        assert!(shown(&mut app));
        app.world_mut().resource_mut::<ScreenGlow>().glow = None;
        app.update();
        assert!(!shown(&mut app));
    }
}
