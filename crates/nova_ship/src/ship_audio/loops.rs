//! The continuous loops: the drive hum on every thruster, the RCS hiss on the
//! ship root, and the railgun's capacitor bank on the lance.
//!
//! Each pass only reports how hard its source is working, as a
//! [`SoundLoop`]'s intensity. Everything after that belongs to `nova_sound`:
//! the category's level and dB range, the release once the source idles, the
//! distance fade, the pan, the freeze behind a paused sim, and the voice caps.
//! A ship's thrusters share one drive voice through the category's per-ship
//! voice count.

use bevy::prelude::*;
use nova_gameplay::prelude::*;
use nova_sound::prelude::*;

use super::RAILGUN_CHARGE_TOP_SPEED;
use crate::{
    prelude::*,
    sections::{
        railgun_section::RailgunSectionChargeSound, thruster_section::ThrusterSectionLoopSound,
    },
};

/// How fast a hum's intensity chases the level of a working source, in units
/// per second. Framerate-independent, and slow enough that a throttle change
/// fades rather than clicks. An idle source is not eased: see [`ease_hum`].
const LOOP_SMOOTHING_RATE: f32 = 8.0;

/// Under this, an easing intensity has arrived. Without it an ease would
/// write a float a hair nearer its target every frame for ever.
const LOOP_SETTLE: f32 = 1e-4;

/// Under this a hum's source is idle.
///
/// Any intensity above zero plays at least the bottom of the category's loop
/// dB range, so a source that only approaches zero would hold its hum at that
/// level for ever.
const HUM_IDLE: f32 = 0.01;

/// The hum intensity a thawed thruster or ship root held when it froze. The
/// next hum pass opens its loop from it, as the world that never froze eased
/// on from it, and takes the marker.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct ResumedHum(pub f32);

/// The hum `owner` holds, as a freeze keeps it: its loop's intensity, or
/// `None` while it has never worked.
///
/// # Panics
///
/// When `owner`'s loop plays at another rate than `1.0`: a hum never
/// changes its rate, so the freeze keeps only the intensity.
pub fn frozen_hum(world: &World, owner: Entity) -> Option<f32> {
    world.get::<SoundLoop>(owner).map(|sound_loop| {
        assert!(
            sound_loop.rate == 1.0,
            "frozen_hum: {owner}'s hum plays at rate {}",
            sound_loop.rate
        );
        sound_loop.intensity
    })
}

/// `current` eased toward `target` by `alpha` of the gap.
fn ease(current: f32, target: f32, alpha: f32) -> f32 {
    let next = current + (target - current) * alpha;
    if (target - next).abs() < LOOP_SETTLE {
        target
    } else {
        next
    }
}

/// Ease `owner`'s hum toward `target`, or start it once the source first works.
///
/// A thawed owner (`resumed`) eases on from the intensity it froze with, and
/// opens its loop even when that eases to zero: the world that never froze
/// kept that loop.
///
/// An idle source reports zero on the same frame, and the engine's release
/// ramps the voice out. An intensity eased to zero would hold the loop at the
/// bottom of its dB range for the whole ease, about a second.
///
/// AUTHORED-OR-SILENT: an owner with no authored loop never gets one. An idle
/// source never opens a voice at all: a torpedo coasting at zero headroom is
/// exactly this case, and there are many of them in a salvo.
#[expect(
    clippy::too_many_arguments,
    reason = "one body for both hums: the owner, its authored loop, its category, its live loop and the step"
)]
fn ease_hum(
    commands: &mut Commands,
    asset_server: &AssetServer,
    owner: Entity,
    authored: Option<&AssetRef<AudioSource>>,
    category: SoundCategoryType,
    sound_loop: Option<Mut<SoundLoop>>,
    resumed: Option<&ResumedHum>,
    target: f32,
    alpha: f32,
) {
    let target = if target < HUM_IDLE { 0.0 } else { target };
    let eased = |current: f32| {
        if target > 0.0 {
            ease(current, target, alpha)
        } else {
            0.0
        }
    };
    if let Some(&ResumedHum(froze)) = resumed {
        commands.entity(owner).try_remove::<ResumedHum>();
        if sound_loop.is_none() {
            let authored = authored.unwrap_or_else(|| {
                panic!("ease_hum: {owner} thawed a hum its design authors no sound for")
            });
            commands.entity(owner).try_insert(SoundLoop {
                intensity: eased(froze),
                ..SoundLoop::new(authored.resolve(asset_server), category)
            });
            return;
        }
    }
    match sound_loop {
        Some(mut sound_loop) => {
            let next = eased(sound_loop.intensity);
            if next != sound_loop.intensity {
                sound_loop.intensity = next;
            }
        }
        None if target > 0.0 => {
            let Some(authored) = authored else {
                return;
            };
            commands.entity(owner).try_insert(SoundLoop {
                intensity: target * alpha,
                ..SoundLoop::new(authored.resolve(asset_server), category)
            });
        }
        None => {}
    }
}

/// Drive each thruster's hum from its own throttle.
///
/// A drive hums while its plume is lit. The throttle spools down on an
/// exponential (`FlightSettings::spool_down_rate`), still pushing the hull,
/// and the plume follows it to its dark step ([`plume_bucket`] 0); the hum
/// idles on that same step, so it never outlives the flame the player sees.
///
/// A ship's thrusters share one voice: the drive category allows one per
/// sound per ship, and the loudest thruster holds it.
pub(super) fn drive_thruster_loops(
    mut commands: Commands,
    time: Res<Time>,
    asset_server: Res<AssetServer>,
    mut q_thrusters: Query<
        (
            Entity,
            &ThrusterSectionInput,
            &ThrusterSectionLoopSound,
            Has<SectionInactiveMarker>,
            Option<&mut SoundLoop>,
            Option<&ResumedHum>,
        ),
        With<ThrusterSectionMarker>,
    >,
) {
    let alpha = (time.delta_secs() * LOOP_SMOOTHING_RATE).clamp(0.0, 1.0);
    for (thruster, input, authored, inactive, sound_loop, resumed) in &mut q_thrusters {
        let target = if inactive || plume_bucket(input.0) == 0 {
            0.0
        } else {
            input.0.min(1.0)
        };
        ease_hum(
            &mut commands,
            &asset_server,
            thruster,
            authored.0.as_ref(),
            SoundCategoryType::Drive,
            sound_loop,
            resumed,
            target,
            alpha,
        );
    }
}

/// Drive the RCS hiss from how hard each ship is fine-adjusting.
///
/// ROOT-based and DRIVER-agnostic: it reads the thrust `rcs_burn_system`
/// delivered on the last fixed tick ([`RcsBudget::applied`]), whether the
/// player's modal or the autopilot wrote the command. A command the burn
/// refused - no capability, a suppressed partner, an empty magazine - pushed
/// nothing, so it hisses nothing.
pub(super) fn drive_rcs_loops(
    mut commands: Commands,
    time: Res<Time>,
    asset_server: Res<AssetServer>,
    mut q_ships: Query<
        (
            Entity,
            &ShipFeedbackSounds,
            &RcsBudget,
            Option<&mut SoundLoop>,
            Option<&ResumedHum>,
        ),
        With<SpaceshipRootMarker>,
    >,
) {
    let alpha = (time.delta_secs() * LOOP_SMOOTHING_RATE).clamp(0.0, 1.0);
    for (root, sounds, budget, sound_loop, resumed) in &mut q_ships {
        ease_hum(
            &mut commands,
            &asset_server,
            root,
            sounds.rcs_loop.as_ref(),
            SoundCategoryType::Rcs,
            sound_loop,
            resumed,
            budget.applied.clamp(0.0, 1.0),
            alpha,
        );
    }
}

/// Drive the lance's charge loop from where each gun is in its cycle.
///
/// The hums EASE; this loop must not. A commit has to be audible on the frame
/// it happens - it is the tell the whole weapon is balanced around - and the
/// shot has to cut the bank dead, because a capacitor tail smeared under the
/// report is just mud. So the loop opens at the bottom of its category's range
/// and is removed outright the frame the gun leaves
/// [`RailgunCharge::Charging`].
///
/// The intensity and the playback RATE rise together with progress, to
/// [`RAILGUN_CHARGE_TOP_SPEED`]. The rate is what makes it read as approaching
/// something rather than holding a note, and the loop is authored on even
/// partials so its seam stays silent at any rate in between.
///
/// AUTHORED-OR-SILENT: a lance with no `charge_sound` charges quietly.
pub(super) fn drive_railgun_charge_loops(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut q_railgun: Query<
        (
            Entity,
            &RailgunSectionConfigHelper,
            &RailgunCharge,
            &RailgunSectionChargeSound,
            Has<SectionInactiveMarker>,
            Option<&mut SoundLoop>,
        ),
        With<RailgunSectionMarker>,
    >,
) {
    for (section, config, charge, authored, inactive, sound_loop) in &mut q_railgun {
        if inactive || !matches!(charge, RailgunCharge::Charging { .. }) {
            if sound_loop.is_some() {
                commands.entity(section).try_remove::<SoundLoop>();
            }
            continue;
        }
        let progress = charge.progress(config.charge_seconds).clamp(0.0, 1.0);
        // Never zero while charging: zero is silence, and the bank must be
        // heard from the frame the charge commits.
        let intensity = progress.max(f32::MIN_POSITIVE);
        let rate = 1.0 + (RAILGUN_CHARGE_TOP_SPEED - 1.0) * progress;
        match sound_loop {
            Some(mut sound_loop) => {
                sound_loop.intensity = intensity;
                sound_loop.rate = rate;
            }
            None => {
                let Some(authored) = authored.0.as_ref() else {
                    continue;
                };
                commands.entity(section).try_insert(SoundLoop {
                    intensity,
                    rate,
                    ..SoundLoop::new(authored.resolve(&asset_server), SoundCategoryType::Charge)
                });
            }
        }
    }
}
