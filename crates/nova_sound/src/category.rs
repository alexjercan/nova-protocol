//! The balance table for category level, range, cooldowns and voice budgets.
//!
//! Game code names a category and never a gain. Every clip is first brought to [`LOUDNESS_TARGET_LUFS`] by its
//! measured [`SoundLoudness`](super::SoundLoudness) gain, so a level here is a
//! loudness relative to that target, not a correction for how hot the file was
//! recorded.
//!
//! [`LOUDNESS_TARGET_LUFS`]: super::LOUDNESS_TARGET_LUFS

use std::num::NonZeroU8;

use bevy::prelude::*;
use nova_events::prelude::Meters;

/// The mixer tracks. A track's slider is the only per-track control.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Reflect)]
pub enum SoundBus {
    /// Sounds that happen in the world: guns, engines, doors, explosions.
    /// Always positional: faded by distance from the listener and panned by
    /// bearing. Scaled by the Effects slider (`WorldVolume`).
    Effect,
    /// Interface and cockpit feedback. Never positional. Scaled by the
    /// Interface slider (`InterfaceVolume`).
    Ui,
    /// Background music. Never positional, and it plays through a frozen
    /// sim. Scaled by the Music slider (`MusicVolume`). Only the
    /// [`MusicDeck`](super::MusicDeck) plays on it.
    Music,
}

/// What kind of sound a cue is. Closed: a new kind is a new row in
/// [`SoundCategoryType::spec`], never a number at a call site. Content names
/// one by its variant in a scenario's `PlaySound` action.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum SoundCategoryType {
    /// A whole ship coming apart: the loudest sound in the game.
    Collapse,
    /// A section, a rock or a warhead blowing up.
    Explosion,
    /// The railgun report.
    HeavyWeapon,
    /// A torpedo leaving its tube.
    Launch,
    /// A torpedo drive lighting.
    Ignition,
    /// A point-defense gun firing.
    Weapon,
    /// A round hitting plate or stone.
    Impact,
    /// A railgun slug hitting.
    HeavyImpact,
    /// A torpedo dying without its warhead: a dud or an intercept.
    TorpedoDeath,
    /// A weapon reloading.
    Reload,
    /// Doors, stows, clamps and ejectors: quiet ship machinery.
    Machinery,
    /// The intake taking a canister.
    Pickup,
    /// A mining beam pulse, landed or refused.
    Mining,
    /// A gun mount clicking on an empty magazine.
    DryFire,
    /// A main drive loop. Loop: intensity is the throttle.
    Drive,
    /// An RCS hiss loop. Loop: intensity is the thruster effort.
    Rcs,
    /// A railgun capacitor whine loop. Loop: intensity is the charge.
    Charge,
    /// A cockpit alarm: incoming lock, hull warning.
    Alarm,
    /// A cockpit tone: lock gained or lost, safety, kill confirm, radar deny.
    Cockpit,
    /// A small cockpit tick: retarget, torpedo closing, ammo dry.
    CockpitTick,
    /// A button press, a panel opening or closing, an accepted action.
    /// A sweep of the ship's sensors. It repeats under the talk and the flight,
    /// so it is a background sound, not a call.
    Scan,
    UiClick,
    /// The smallest interface cue: the pointer arriving on a button, a slider
    /// detent, a keystroke, a rotation step. Fired in streams, so it is the
    /// quietest row and repeats at most every 75 ms.
    UiTick,
    /// A command or an operation that succeeded, and the terminal's power
    /// sweeps.
    UiConfirm,
    /// A refused press, a failed command: the deny buzz.
    UiError,
    /// A line posted to the HUD notice slot.
    Notice,
    /// An objective posted, completed or failed.
    Objective,
    /// A comms line showing on the panel.
    Comms,
    /// A part seated in or lifted out of the editor grid.
    Editor,
    /// A creator listening to a sound file in the editor.
    Preview,
    /// The terminal's ambient bed. Loop: intensity is on or off.
    TerminalBed,
    /// A music track, played by the [`MusicDeck`](super::MusicDeck). Not a
    /// cue: a one-shot or a loop of it is refused.
    Music,
}

/// One row of the balance table.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct SoundCategory {
    /// The track that scales it, and whether it is positional.
    pub bus: SoundBus,
    /// The level relative to the loudness target, in dB.
    pub level_db: f32,
    /// Inside this distance an [`SoundBus::Effect`] sound plays at its full
    /// level; beyond it the level falls as `reference / distance`.
    pub reference: Meters,
    /// The distance at which an [`SoundBus::Effect`] sound has faded to
    /// silence.
    pub max: Meters,
    /// How many copies of one sound may play at once from one root entity.
    /// The oldest one-shot is stopped for a new one; a loop over the count is
    /// held silent.
    pub max_voices: u8,
    /// Concurrent one-shots across all clips and sources in this category.
    /// A full budget refuses new voices before they open a sink.
    pub one_shot_budget: Option<NonZeroU8>,
    /// The least time between two one-shots of one sound from one root
    /// entity, in seconds. Routine UI and cockpit ticks and notices share an
    /// interval with every other clip in their category.
    pub repeat_interval: f32,
    /// Which loops keep sounding when the loop cap is full: a higher priority
    /// wins before level is compared.
    pub priority: u8,
    /// For a loop category, the `(at zero, at full)` dB offsets that intensity
    /// maps between. `None` for a one-shot category.
    pub loop_db: Option<(f32, f32)>,
}

/// The share of [`SoundCategory::max`] over which the fade to silence runs.
const FADE_OUT_SHARE: f32 = 0.25;

impl SoundCategoryType {
    /// Every category, for the table checks.
    pub const ALL: [Self; 32] = [
        Self::Collapse,
        Self::Explosion,
        Self::HeavyWeapon,
        Self::Launch,
        Self::Ignition,
        Self::Weapon,
        Self::Impact,
        Self::HeavyImpact,
        Self::TorpedoDeath,
        Self::Reload,
        Self::Machinery,
        Self::Pickup,
        Self::Mining,
        Self::DryFire,
        Self::Drive,
        Self::Rcs,
        Self::Charge,
        Self::Alarm,
        Self::Cockpit,
        Self::CockpitTick,
        Self::Scan,
        Self::UiClick,
        Self::UiTick,
        Self::UiConfirm,
        Self::UiError,
        Self::Notice,
        Self::Objective,
        Self::Comms,
        Self::Editor,
        Self::Preview,
        Self::TerminalBed,
        Self::Music,
    ];

    /// The balance table.
    ///
    /// Realism sets the order: quiet machinery sits well under the guns, the
    /// guns sit under the explosions and the railgun, and a ship collapsing is
    /// the loudest thing in the world. The cockpit alarm sets the ceiling: at
    /// its reference distance no single world voice peaks over a hull or lock
    /// warning (50 ms K-weighted peak), so the warning is never masked by the
    /// event it warns about. One explosion sits about 5 dB under the collapse,
    /// so the four a breaking hull may stack reach the alarm, not past it. The
    /// drive hum at full thrust sits about 8 LU over the music, not 14.
    /// The RCS hiss shares the guns' reference distance and sits 9 dB under
    /// them at every range, with a narrow loop range: it runs under most
    /// flying, so it is a bed, not a cue. A torpedo's launch and ignition sit
    /// under the drive hum that follows them and over the guns, so the start
    /// does not jump out ahead of the flight.
    ///
    /// The interface sits under the loud half of the world: a click is heard
    /// at the level of a nearby gun, never over a launch or the drive.
    /// Objective cues are the loudest interface rows because they must read
    /// in a fight; the tick is the quietest because it fires in streams.
    ///
    /// Music sits under the guns, so a fight reads over the score. Its two
    /// voices are the outgoing and the incoming track of a crossfade.
    pub const fn spec(self) -> SoundCategory {
        use SoundBus::{Effect, Music, Ui};
        //                      bus     dB     ref m   max m   voices repeat prio loop dB          budget
        match self {
            Self::Collapse => row(Effect, -6.0, 600.0, 10_000.0, 2, 0.10, 0, None, 0),
            Self::Explosion => row(Effect, -12.0, 400.0, 8_000.0, 4, 0.06, 0, None, 0),
            Self::HeavyWeapon => row(Effect, -6.0, 400.0, 8_000.0, 2, 0.0, 0, None, 0),
            Self::Launch => row(Effect, -9.0, 250.0, 5_000.0, 2, 0.10, 0, None, 0),
            Self::Ignition => row(Effect, -12.0, 250.0, 5_000.0, 2, 0.10, 0, None, 0),
            Self::Weapon => row(Effect, -17.0, 200.0, 3_000.0, 6, 0.075, 0, None, 4),
            Self::Impact => row(Effect, -16.0, 150.0, 2_500.0, 4, 0.08, 0, None, 3),
            Self::HeavyImpact => row(Effect, -8.0, 250.0, 5_000.0, 2, 0.0, 0, None, 0),
            Self::TorpedoDeath => row(Effect, -10.0, 200.0, 3_000.0, 2, 0.08, 0, None, 0),
            Self::Reload => row(Effect, -16.0, 40.0, 800.0, 1, 0.0, 0, None, 0),
            Self::Machinery => row(Effect, -22.0, 30.0, 600.0, 1, 0.15, 0, None, 0),
            Self::Pickup => row(Effect, -16.0, 30.0, 600.0, 1, 0.0, 0, None, 0),
            Self::Mining => row(Effect, -14.0, 60.0, 1_500.0, 1, 0.0, 0, None, 0),
            Self::DryFire => row(Effect, -20.0, 20.0, 300.0, 1, 0.0, 0, None, 0),
            Self::Drive => row(
                Effect,
                -11.0,
                250.0,
                6_000.0,
                1,
                0.0,
                2,
                Some((-18.0, 0.0)),
                0,
            ),
            Self::Rcs => row(
                Effect,
                -26.0,
                200.0,
                1_500.0,
                1,
                0.0,
                1,
                Some((-8.0, 0.0)),
                0,
            ),
            Self::Charge => row(
                Effect,
                -6.0,
                100.0,
                3_000.0,
                1,
                0.0,
                3,
                Some((-9.0, 0.0)),
                0,
            ),
            Self::Alarm => row(Ui, -5.0, 0.0, 0.0, 1, 0.0, 0, None, 0),
            Self::Cockpit => row(Ui, -6.0, 0.0, 0.0, 1, 0.0, 0, None, 0),
            Self::CockpitTick => row(Ui, -15.0, 0.0, 0.0, 1, 0.1, 0, None, 0),
            Self::Scan => row(Ui, -17.0, 0.0, 0.0, 1, 0.0, 0, None, 0),
            Self::UiClick => row(Ui, -14.0, 0.0, 0.0, 1, 0.0, 0, None, 0),
            Self::UiTick => row(Ui, -19.0, 0.0, 0.0, 1, 0.075, 0, None, 1),
            Self::UiConfirm => row(Ui, -9.0, 0.0, 0.0, 1, 0.0, 0, None, 0),
            Self::UiError => row(Ui, -9.0, 0.0, 0.0, 1, 0.0, 0, None, 0),
            Self::Notice => row(Ui, -12.0, 0.0, 0.0, 1, 0.2, 0, None, 1),
            Self::Objective => row(Ui, -5.0, 0.0, 0.0, 1, 0.0, 0, None, 0),
            Self::Comms => row(Ui, -13.0, 0.0, 0.0, 1, 0.0, 0, None, 0),
            Self::Editor => row(Ui, -9.0, 0.0, 0.0, 1, 0.0, 0, None, 0),
            Self::Preview => row(Ui, -6.0, 0.0, 0.0, 1, 0.0, 0, None, 0),
            Self::TerminalBed => row(Ui, -24.0, 0.0, 0.0, 1, 0.0, 0, Some((0.0, 0.0)), 0),
            Self::Music => row(Music, -16.0, 0.0, 0.0, 2, 0.0, 0, None, 0),
        }
    }

    /// Whether alternative clips share one UI cooldown.
    pub(crate) const fn shares_ui_repeat(self) -> bool {
        matches!(self, Self::UiTick | Self::Notice | Self::CockpitTick)
    }

    /// The track this category plays on.
    pub const fn bus(self) -> SoundBus {
        self.spec().bus
    }

    /// Whether this is a loop category.
    pub const fn is_loop(self) -> bool {
        self.spec().loop_db.is_some()
    }
}

/// One table row. A function and not a struct literal so the table reads as
/// one aligned line per category.
#[expect(
    clippy::too_many_arguments,
    reason = "one argument per table column, named by the column header"
)]
const fn row(
    bus: SoundBus,
    level_db: f32,
    reference: f32,
    max: f32,
    max_voices: u8,
    repeat_interval: f32,
    priority: u8,
    loop_db: Option<(f32, f32)>,
    one_shot_budget: u8,
) -> SoundCategory {
    SoundCategory {
        bus,
        level_db,
        reference: Meters(reference),
        max: Meters(max),
        max_voices,
        one_shot_budget: NonZeroU8::new(one_shot_budget),
        repeat_interval,
        priority,
        loop_db,
    }
}

impl SoundCategory {
    /// [`Self::level_db`] as a linear amplitude factor.
    pub fn level(self) -> f32 {
        db_to_gain(self.level_db)
    }

    /// The linear factor a loop at `intensity` plays at, on top of
    /// [`Self::level`]. Zero intensity is silent; above it the dB offset runs
    /// linearly across [`Self::loop_db`]. A one-shot category returns `1.0`.
    pub fn intensity_gain(self, intensity: f32) -> f32 {
        let Some((low, high)) = self.loop_db else {
            return 1.0;
        };
        let intensity = intensity.clamp(0.0, 1.0);
        if intensity <= 0.0 {
            return 0.0;
        }
        db_to_gain(low + (high - low) * intensity)
    }

    /// The distance fade for a sound `distance` from the listener.
    ///
    /// Full level inside [`Self::reference`]; beyond it inverse distance,
    /// `reference / distance`; then a smoothstep to zero over the last
    /// quarter before [`Self::max`]. Silent at and past `max`.
    pub fn distance_fade(self, distance: Meters) -> f32 {
        let distance = distance.get().max(0.0);
        let max = self.max.get();
        if distance >= max {
            return 0.0;
        }
        let reference = self.reference.get().max(f32::MIN_POSITIVE);
        let inverse = if distance <= reference {
            1.0
        } else {
            reference / distance
        };
        let fade_start = max * (1.0 - FADE_OUT_SHARE);
        if distance <= fade_start {
            return inverse;
        }
        let t = (distance - fade_start) / (max - fade_start);
        inverse * (1.0 - t * t * (3.0 - 2.0 * t))
    }
}

/// A dB value as a linear amplitude factor.
pub fn db_to_gain(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}
