//! The glow around the edge of the screen: a scenario's alert.
//!
//! A scenario's `ScreenEffect` action posts it, and the event-world sync
//! (nova_scenario) writes [`ScreenGlow`] here with the effect's age on the
//! scenario's own pause-frozen clock. The glow pulses, fades out at the end of
//! its time, and covers no words: it draws under the HUD, and the middle of
//! the screen stays clear.
//!
//! Untagged by `HudTier`, so the player's own HUD toggle cannot delete a shot's
//! alert while the shot keeps running.

use std::f32::consts::PI;

use bevy::prelude::*;
use nova_ui::prelude::*;

/// The `ScreenGlow` resource and the glow it holds.
pub mod prelude {
    pub use super::{EdgeGlow, ScreenGlow};
}

/// One posted glow, as the HUD needs it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EdgeGlow {
    /// Its color. The alpha scales the strength.
    pub color: Color,
    /// How strong a pulse is at its peak, `0..=1`.
    pub intensity: f32,
    /// How many times it pulses in `seconds`.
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
    pub glow: Option<EdgeGlow>,
}

/// Marker for the full-screen node that draws the glow.
#[derive(Component, Debug)]
struct ScreenGlowMarker;

/// Seconds the glow takes to come up.
const RISE_SECS: f32 = 0.2;
/// Seconds the glow takes to leave, at the end of its authored time.
const FADE_SECS: f32 = 0.6;
/// What is left of the glow between two pulses, as a share of the peak.
const REST_SHARE: f32 = 0.25;
/// How far the glow reaches in from each edge, in percent of the screen height.
const REACH_VH: f32 = 26.0;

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

fn spawn_screen_glow(mut commands: Commands) {
    commands.spawn((
        Name::new("ScreenGlow"),
        ScreenGlowMarker,
        // Over the intro card's lower bar, which shares the layer.
        GlobalZIndex(HUD_BACK_Z),
        ZIndex(1),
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

/// How strongly the glow draws at this point in its life, `0..=1`.
fn glow_strength(glow: &EdgeGlow) -> f32 {
    if glow.age < 0.0 || glow.age >= glow.seconds {
        return 0.0;
    }
    let rise = (glow.age / RISE_SECS).min(1.0);
    let fade = ((glow.seconds - glow.age) / FADE_SECS).min(1.0);
    #[expect(clippy::cast_precision_loss, reason = "a small count, for a wave")]
    let beat = (PI * glow.pulses as f32 * glow.age / glow.seconds)
        .sin()
        .powi(2);
    glow.intensity * rise * fade * (REST_SHARE + (1.0 - REST_SHARE) * beat)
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
        *gradient = edge_bands(glow.color, glow_strength(glow));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(age: f32) -> f32 {
        glow_strength(&EdgeGlow {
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
        app.world_mut().resource_mut::<ScreenGlow>().glow = Some(EdgeGlow {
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
