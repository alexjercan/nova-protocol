//! `ScreenEffect`: an effect over the whole screen, fired from a beat.
//!
//! The effect lives in the event world, on the scenario's pause-frozen clock,
//! and the HUD draws it. It ends by itself. A skip or a `CancelCinematic` of
//! the scene that showed it, the outcome screen and the end of the scenario
//! take it down at once.

use bevy::prelude::*;
use nova_events::prelude::*;

use crate::prelude::*;

/// The longest time one effect may last, in seconds.
pub const SCREEN_EFFECT_SECONDS_MAX: f32 = 60.0;
/// The most pulses in one second. Faster flashes of the screen can cause a
/// seizure (WCAG 2.3.1, three flashes).
pub const SCREEN_EFFECT_PULSE_RATE_MAX: f32 = 3.0;

/// What a [`ScreenEffectActionConfig`] shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ScreenEffectType {
    /// A glow that pulses around the edge of the screen.
    Alert,
}

/// Show one effect over the whole screen. A second effect replaces the first.
/// RON: `ScreenEffect((effect: Alert, color: Srgba((red: 1.0, green: 0.1,
/// blue: 0.08, alpha: 1.0)), intensity: 0.8, seconds: 4.0, pulses: 4))`.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ScreenEffectActionConfig {
    /// What it shows.
    pub effect: ScreenEffectType,
    /// Its color. The alpha scales the strength.
    pub color: Color,
    /// How strong it is at its peak: more than 0, at most 1.
    pub intensity: f32,
    /// How long it lasts, fades included.
    pub seconds: f32,
    /// How many times it pulses in that time.
    pub pulses: u32,
}

impl ScreenEffectActionConfig {
    /// Why the effect cannot show, if it cannot. The lint reads this, and the
    /// load refuses what the lint refuses.
    pub fn fault(&self) -> Option<String> {
        let Self {
            effect: _,
            color,
            intensity,
            seconds,
            pulses,
        } = self;
        let color = color.to_srgba();
        if ![color.red, color.green, color.blue, color.alpha]
            .iter()
            .all(|channel| (0.0..=1.0).contains(channel))
            || color.alpha == 0.0
        {
            return Some(
                "needs a color with every channel from 0 to 1 and an alpha over 0".to_string(),
            );
        }
        if !(*intensity > 0.0 && *intensity <= 1.0) {
            return Some(format!(
                "needs an intensity over 0 and at most 1, got {intensity}"
            ));
        }
        if !(*seconds > 0.0 && *seconds <= SCREEN_EFFECT_SECONDS_MAX) {
            return Some(format!(
                "must last more than 0 and at most {SCREEN_EFFECT_SECONDS_MAX} seconds, got \
                 {seconds}"
            ));
        }
        if *pulses == 0 {
            return Some("needs at least 1 pulse".to_string());
        }
        #[expect(clippy::cast_precision_loss, reason = "a rate against a small limit")]
        let rate = *pulses as f32 / seconds;
        (rate > SCREEN_EFFECT_PULSE_RATE_MAX).then(|| {
            format!(
                "pulses {rate:.1} times a second; more than {SCREEN_EFFECT_PULSE_RATE_MAX} can \
                 cause a seizure"
            )
        })
    }
}

impl EventAction<NovaEventWorld> for ScreenEffectActionConfig {
    fn action(&self, world: &mut NovaEventWorld, _: &GameEventInfo) {
        debug!("ScreenEffect: {:?} for {}s", self.effect, self.seconds);
        world.post_screen_effect(self.clone());
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    fn alert() -> ScreenEffectActionConfig {
        ScreenEffectActionConfig {
            effect: ScreenEffectType::Alert,
            color: Color::srgb(1.0, 0.1, 0.08),
            intensity: 0.8,
            seconds: 4.0,
            pulses: 4,
        }
    }

    #[test]
    fn an_effect_ends_on_the_scenario_clock_and_with_the_scenario() {
        let mut world = NovaEventWorld::default();
        world.post_screen_effect(alert());
        world.advance_scenario_elapsed(3.9);
        let (_, age) = world.screen_effect().expect("still inside its time");
        assert!((age - 3.9).abs() < 1e-4, "the age is scenario time: {age}");
        world.advance_scenario_elapsed(0.1);
        assert!(world.screen_effect().is_none(), "its time ran out");

        world.post_screen_effect(alert());
        world.clear();
        assert!(world.screen_effect().is_none(), "teardown takes it");
    }

    /// Both early ways out of a scene take the effect the scene showed, and
    /// leave one that another handler showed.
    #[test]
    fn a_skip_or_a_cancel_takes_the_effect_of_the_scene_down() {
        for skip in [true, false] {
            for from_the_scene in [true, false] {
                let mut world = NovaEventWorld::default();
                let mut actions = Vec::new();
                if from_the_scene {
                    actions.push(EventActionConfig::ScreenEffect(alert()));
                } else {
                    world.post_screen_effect(alert());
                }
                let step = |after, actions| SequenceStepConfig {
                    after: Some(after),
                    actions,
                    ..default()
                };
                world.start_cinematic(
                    "opening".to_string(),
                    Arc::new(vec![step(0.0, actions), step(9.0, Vec::new())]),
                    true,
                );
                while let Some((actions, _)) = world.take_ready_sequence_step(0.0) {
                    for action in &actions {
                        action.action(&mut world, &default());
                    }
                }
                world.advance_scenario_elapsed(1.0);
                assert!(world.screen_effect().is_some());

                if skip {
                    assert!(world.skip_cinematic());
                } else {
                    world.cancel_cinematic("opening");
                }
                assert_eq!(world.screen_effect().is_none(), from_the_scene);
            }
        }
    }

    #[test]
    fn a_value_outside_its_bounds_is_a_fault() {
        assert_eq!(alert().fault(), None);
        let faulty = |edit: fn(&mut ScreenEffectActionConfig)| {
            let mut config = alert();
            edit(&mut config);
            config.fault().is_some()
        };
        assert!(faulty(|it| it.color = Color::srgba(1.0, 0.0, 0.0, 0.0)));
        assert!(faulty(|it| it.color = Color::srgb(2.0, 0.0, 0.0)));
        assert!(faulty(|it| it.color = Color::srgb(f32::NAN, 0.0, 0.0)));
        for bad in [0.0, -1.0, 1.1, f32::NAN] {
            let mut config = alert();
            config.intensity = bad;
            assert!(config.fault().is_some(), "intensity {bad}");
        }
        for bad in [0.0, -1.0, 61.0, f32::NAN, f32::INFINITY] {
            let mut config = alert();
            config.seconds = bad;
            assert!(config.fault().is_some(), "seconds {bad}");
        }
        assert!(faulty(|it| it.pulses = 0));
        assert!(faulty(|it| it.pulses = 13), "over 3 pulses a second");
        assert!(!faulty(|it| it.pulses = 12));
    }

    #[cfg(feature = "serde")]
    #[test]
    fn an_effect_round_trips_through_authored_ron() {
        let action = EventActionConfig::ScreenEffect(alert());
        let text = ron::to_string(&action).unwrap();
        let EventActionConfig::ScreenEffect(read) = ron::from_str(&text).unwrap() else {
            panic!("ScreenEffect variant");
        };
        assert_eq!(read, alert());
    }
}
