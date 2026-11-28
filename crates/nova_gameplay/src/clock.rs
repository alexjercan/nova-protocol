//! The play-time clock of an open world.
//!
//! Nothing frozen simulates, so the world needs one number that says how
//! much play passed while a cell stood frozen, and how long a station's job
//! offer has stood: the seconds the virtual clock ran while a world was
//! armed. Every hold on the simulation (the pause overlay, the interface, a
//! scenario load, a world resume, see [`crate::freeze`]) pauses the virtual
//! clock, so the play-time clock stops with it by construction.
//!
//! It lives here, below the world crates, because the Ships pane reads it
//! to show how long an offer has left. `nova_world` owns its lifetime:
//! `NovaWorldPlugin` advances it in its `Observe` stage, so a body frozen in
//! `Retire` or `Adopt` is stamped with this frame's time and a save after
//! `Retire` carries the same value; `clear_sector_work` resets it on the
//! frames it forgets the ledger, and `nova_world_base` restores a saved clock
//! on the arming frame, between the two.

use bevy::prelude::*;

/// Glob-import surface: `use nova_gameplay::clock::prelude::*`.
pub mod prelude {
    pub use super::{
        advance_presentation_clock, advance_world_clock, play_time_text, PresentationClock,
        WorldClock,
    };
}

/// Play time of the open world: the seconds the virtual clock ran while a
/// world was armed. Saved with the world, reset with the frozen ledger.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct WorldClock {
    /// Seconds of unpaused, armed play.
    pub play_seconds: f64,
}

impl WorldClock {
    /// The play seconds that passed since a body was frozen at `frozen_at`.
    ///
    /// # Panics
    ///
    /// When `frozen_at` is ahead of the clock: a body stamped by a later
    /// world than the one thawing it, which no save or session can produce.
    pub fn elapsed_since(self, frozen_at: f64) -> f64 {
        assert!(
            frozen_at <= self.play_seconds,
            "nova_gameplay: a body froze at {frozen_at} s of play but the clock reads {} s",
            self.play_seconds
        );
        self.play_seconds - frozen_at
    }
}

/// The seconds the virtual clock ran in this app, in every mode: the clock a
/// HUD pulse takes its phase from. The app's own `Time` counts from boot, so a
/// Load would put every pulse on another phase; a save carries this one and a
/// Load puts it back.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct PresentationClock {
    /// Seconds of unpaused virtual time.
    pub seconds: f64,
}

impl PresentationClock {
    /// The reading as a pulse phase takes it.
    pub fn secs(self) -> f32 {
        self.seconds as f32
    }
}

/// Advance the presentation clock by this frame's virtual delta.
pub fn advance_presentation_clock(time: Res<Time<Virtual>>, mut clock: ResMut<PresentationClock>) {
    clock.seconds += time.delta_secs_f64();
}

/// A play-time reading as a clock face, `h:mm:ss`, as the Map's discovery
/// log shows it. A reading the clock never wrote (negative, NaN) reads as
/// zero rather than as a sign.
pub fn play_time_text(play_seconds: f64) -> String {
    let total = if play_seconds.is_finite() && play_seconds > 0.0 {
        play_seconds.floor() as u64
    } else {
        0
    };
    format!("{}:{:02}:{:02}", total / 3600, total / 60 % 60, total % 60)
}

/// Advance the clock by this frame's virtual delta, which is zero while
/// anything holds the simulation.
pub fn advance_world_clock(time: Res<Time<Virtual>>, mut clock: ResMut<WorldClock>) {
    let delta = time.delta_secs_f64();
    if delta > 0.0 {
        clock.play_seconds += delta;
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::time::TimeUpdateStrategy;

    use super::*;

    /// An app on a manual 100 ms clock that advances the world clock every
    /// update, warmed past the first update, whose delta is zero.
    fn clock_app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            100,
        )));
        app.init_resource::<WorldClock>();
        app.add_systems(Update, advance_world_clock);
        app.update();
        app
    }

    fn play_seconds(app: &App) -> f64 {
        app.world().resource::<WorldClock>().play_seconds
    }

    /// The clock counts unpaused virtual time and stands still while the
    /// virtual clock is paused, so a pause overlay never adds play time.
    #[test]
    fn the_clock_counts_unpaused_time_only() {
        let mut app = clock_app();
        assert_eq!(play_seconds(&app), 0.0, "a fresh world has seen no play");

        app.update();
        app.update();
        let running = play_seconds(&app);
        assert!(
            (running - 0.2).abs() < 1e-9,
            "two 100 ms frames are 0.2 s of play, not {running}"
        );

        app.world_mut().resource_mut::<Time<Virtual>>().pause();
        for _ in 0..5 {
            app.update();
        }
        assert_eq!(
            play_seconds(&app),
            running,
            "a paused frame adds no play time"
        );

        app.world_mut().resource_mut::<Time<Virtual>>().unpause();
        app.update();
        let resumed = play_seconds(&app);
        assert!(
            (resumed - 0.3).abs() < 1e-9,
            "the clock runs again after the unpause, not {resumed}"
        );
    }

    /// The clock face carries hours past 9, pads minutes and seconds, floors
    /// the fraction and reads zero for a reading the clock never wrote.
    #[test]
    fn play_time_text_reads_hours_minutes_seconds() {
        assert_eq!(play_time_text(0.0), "0:00:00");
        assert_eq!(play_time_text(59.9), "0:00:59");
        assert_eq!(play_time_text(3_661.0), "1:01:01");
        assert_eq!(play_time_text(36_000.0 + 5.0), "10:00:05");
        assert_eq!(play_time_text(-3.0), "0:00:00");
        assert_eq!(play_time_text(f64::NAN), "0:00:00");
    }

    /// The elapsed time a thaw reads is the clock less the freeze stamp, and
    /// a stamp from the future is a fault, not a negative number.
    #[test]
    fn elapsed_is_the_clock_less_the_freeze_stamp() {
        let clock = WorldClock { play_seconds: 25.0 };
        assert_eq!(clock.elapsed_since(10.0), 15.0);
        assert_eq!(clock.elapsed_since(25.0), 0.0);
        let ahead = std::panic::catch_unwind(|| clock.elapsed_since(30.0));
        assert!(
            ahead.is_err(),
            "a body stamped ahead of the clock is refused"
        );
    }
}
