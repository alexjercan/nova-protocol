//! Background music: the [`MusicDeck`] and the voices it plays.
//!
//! The deck plays one track at a time on [`SoundBus::Music`], crossfades to
//! the next, ducks and stops. It knows tracks and fades, not game states:
//! whoever picks the music calls [`MusicDeck::play`], [`MusicDeck::stop`] and
//! [`MusicDeck::duck`], and reads [`MusicDeck::status`] to know when a track
//! ended.
//!
//! A music voice is a [`MusicVoice`], not a [`SoundVoice`](super::SoundVoice),
//! because the one-shot rules do not fit a track:
//!
//! - it is never dropped as inaudible: a track started with the slider at 0
//!   plays on at gain 0, so raising the slider brings it in mid-track;
//! - it is never retired for want of a sink: with no audio device the deck
//!   reports [`MusicDeckStatusType::NoOutput`] and holds, so a headless run
//!   does not see a track end every two seconds;
//! - no repeat interval or voice count applies: the deck holds at most two
//!   voices, the outgoing and the incoming track of a crossfade.
//!
//! It plays through a frozen sim and through the end of a scenario: the
//! freeze and the stop hooks touch world voices only. Its ramps run on the
//! real clock for the same reason.
//!
//! A save keeps the deck whole ([`SavedMusicDeck`]): the duck, the status,
//! a request not applied yet, and each voice with its fade and its place in
//! the song. A voice with no sink keeps its place on the real clock, so a
//! headless run saves it too. Like every voice it publishes its
//! [`VoiceMix`], and its player is built by the voice module's one
//! constructor.
//!
//! ```text
//! gain = clip loudness gain x Music row level x fade x duck
//!        x Music slider x master
//! ```

use std::{f32::consts::FRAC_PI_2, time::Duration};

use bevy::{
    audio::{AudioSinkPlayback, PlaybackMode, Volume},
    prelude::*,
};

use super::{
    bus::Mixer,
    category::{db_to_gain, SoundBus, SoundCategoryType},
    loudness::SoundLoudness,
    voice::{voice_player, VoiceMarker, VoiceMix},
};

/// How long a music voice may wait for its sink, after its player is built,
/// before the deck reports [`MusicDeckStatusType::NoOutput`].
///
/// Bevy opens a sink in the frame after the player is built when there is an
/// audio device, and never when there is none.
const MUSIC_SINK_GRACE: Duration = Duration::from_secs(2);

/// What the deck's current track is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum MusicDeckStatusType {
    /// No track: nothing was played yet, or the deck was stopped. An
    /// outgoing track may still be fading out.
    #[default]
    Idle,
    /// The track waits for its clip's loudness measure or for its sink.
    Starting,
    /// The track plays.
    Playing,
    /// The track played to its end. The deck holds silent until the next
    /// [`MusicDeck::play`] or [`MusicDeck::stop`].
    Ended,
    /// The track has no sink: there is no audio device. The track holds and
    /// never ends; its mix is still published.
    NoOutput,
}

/// A request the deck's systems apply in the next mixing pass.
#[derive(Clone, Debug)]
enum MusicRequest {
    Play {
        track: Handle<AudioSource>,
        fade: Duration,
    },
    Stop {
        fade: Duration,
    },
}

/// The duck: an attenuation on every music voice, ramped in dB.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct MusicDuck {
    /// The attenuation now, in dB. Zero or below.
    db: f32,
    /// Where the ramp is heading, in dB.
    target: f32,
    /// The ramp speed, in dB per second.
    rate: f32,
}

impl MusicDuck {
    fn step(&mut self, dt: f32) {
        self.db = ramp(self.db, self.target, self.rate, dt);
    }

    fn gain(self) -> f32 {
        db_to_gain(self.db)
    }
}

/// The background-music player.
///
/// Calls take effect in the next [`SoundSystems`](super::SoundSystems) pass.
/// When several calls land in one frame, the last [`Self::play`] or
/// [`Self::stop`] wins.
#[derive(Resource, Debug, Default)]
pub struct MusicDeck {
    request: Option<MusicRequest>,
    duck: MusicDuck,
    status: MusicDeckStatusType,
    /// The serial the next voice spawns with.
    next_serial: u64,
    /// Whether the missing output was logged in this run.
    no_output_logged: bool,
}

impl MusicDeck {
    /// Crossfade to `track` over `fade`: the current track fades out while
    /// `track` fades in. A track that is already the current one plays on.
    /// A `track` that still fades out comes back up from where it is, at its
    /// place in the song. Any other track still fading out from an earlier
    /// crossfade is cut at once, so at most two voices sound.
    pub fn play(&mut self, track: Handle<AudioSource>, fade: Duration) {
        self.request = Some(MusicRequest::Play { track, fade });
        self.status = MusicDeckStatusType::Starting;
    }

    /// Fade every track out over `fade`.
    pub fn stop(&mut self, fade: Duration) {
        self.request = Some(MusicRequest::Stop { fade });
        self.status = MusicDeckStatusType::Idle;
    }

    /// Ramp the music to `db` below its level over `fade`. `0.0` lifts the
    /// duck; a positive value is read as `0.0`.
    pub fn duck(&mut self, db: f32, fade: Duration) {
        let target = db.min(0.0);
        let distance = (target - self.duck.db).abs();
        self.duck.target = target;
        self.duck.rate = rate_over(distance, fade);
    }

    /// What the current track is doing.
    pub fn status(&self) -> MusicDeckStatusType {
        self.status
    }
}

/// One track the deck is playing. Spawned and retired by the deck; read it,
/// never spawn it.
#[derive(Component, Clone, Debug)]
#[require(VoiceMarker)]
pub struct MusicVoice {
    sound: Handle<AudioSource>,
    /// The fade's progress, `0.0..=1.0`, shaped by [`equal_power`].
    fade: f32,
    /// Where the fade is heading: `1.0` for the current track, `0.0` for an
    /// outgoing one.
    target: f32,
    /// The fade's speed, in progress per second.
    rate: f32,
    /// The deck's spawn count when it was spawned: the newest outgoing voice
    /// is the one a crossfade keeps.
    serial: u64,
    /// Real time since its player was built; `None` before.
    since_built: Option<Duration>,
    /// Its place in the song: the sink's position, or real time played
    /// since the player was built while there is no sink.
    position: Duration,
}

impl MusicVoice {
    /// The track.
    pub fn sound(&self) -> &Handle<AudioSource> {
        &self.sound
    }

    /// Whether this is the deck's current track and not an outgoing one.
    pub fn is_current(&self) -> bool {
        self.target > 0.0
    }
}

/// The asset path a save names `track` by.
///
/// # Errors
///
/// A clip built in code, with no asset path a Load could load again.
#[cfg(feature = "serde")]
pub fn saved_track(track: &Handle<AudioSource>) -> Result<String, String> {
    track
        .path()
        .map(ToString::to_string)
        .ok_or_else(|| format!("the music clip {:?} has no asset path to save", track.id()))
}

/// A [`MusicDeck`] and its voices as a save keeps them: each clip by its
/// asset path.
#[cfg(feature = "serde")]
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedMusicDeck {
    /// A [`MusicDeck::play`] or [`MusicDeck::stop`] not applied yet.
    pub request: Option<SavedMusicRequest>,
    /// The duck now, where it heads and how fast, in dB and dB per second.
    pub duck: (f32, f32, f32),
    /// What the current track is doing.
    pub status: MusicDeckStatusType,
    /// The serial the next voice spawns with.
    pub next_serial: u64,
    /// Every voice, in serial order.
    pub voices: Vec<SavedMusicVoice>,
}

/// A deck request as a save keeps it.
#[cfg(feature = "serde")]
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum SavedMusicRequest {
    /// Crossfade to the clip at this path.
    Play {
        /// The clip's asset path.
        track: String,
        /// The crossfade.
        fade: Duration,
    },
    /// Fade every track out.
    Stop {
        /// The fade.
        fade: Duration,
    },
}

/// A [`MusicVoice`] as a save keeps it.
#[cfg(feature = "serde")]
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedMusicVoice {
    /// The clip's asset path.
    pub sound: String,
    /// The fade's progress, its target and its speed.
    pub fade: (f32, f32, f32),
    /// The deck's spawn count when it was spawned.
    pub serial: u64,
    /// Real time since its player was built; `None` before.
    pub since_built: Option<Duration>,
    /// Its place in the song.
    pub position: Duration,
}

/// `world`'s deck and its voices, as a save keeps them.
///
/// # Errors
///
/// From [`saved_track`]: a clip with no asset path.
#[cfg(feature = "serde")]
pub fn save_music_deck(world: &mut World) -> Result<SavedMusicDeck, String> {
    let mut voices = world
        .query::<&MusicVoice>()
        .iter(world)
        .map(|voice| {
            Ok(SavedMusicVoice {
                sound: saved_track(&voice.sound)?,
                fade: (voice.fade, voice.target, voice.rate),
                serial: voice.serial,
                since_built: voice.since_built,
                position: voice.position,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    voices.sort_by_key(|voice| voice.serial);
    let deck = world.resource::<MusicDeck>();
    let request = match &deck.request {
        None => None,
        Some(MusicRequest::Play { track, fade }) => Some(SavedMusicRequest::Play {
            track: saved_track(track)?,
            fade: *fade,
        }),
        Some(MusicRequest::Stop { fade }) => Some(SavedMusicRequest::Stop { fade: *fade }),
    };
    Ok(SavedMusicDeck {
        request,
        duck: (deck.duck.db, deck.duck.target, deck.duck.rate),
        status: deck.status,
        next_serial: deck.next_serial,
        voices,
    })
}

/// Put `saved` back as `world`'s deck: every live voice is cut, and each
/// saved one comes back at its fade and its place in the song.
#[cfg(feature = "serde")]
pub fn restore_music_deck(world: &mut World, saved: SavedMusicDeck) {
    let live: Vec<Entity> = world
        .query_filtered::<Entity, With<MusicVoice>>()
        .iter(world)
        .collect();
    for entity in live {
        world.entity_mut(entity).despawn();
    }
    let load = |world: &World, path: String| world.resource::<AssetServer>().load(path);
    let request = saved.request.map(|request| match request {
        SavedMusicRequest::Play { track, fade } => MusicRequest::Play {
            track: load(world, track),
            fade,
        },
        SavedMusicRequest::Stop { fade } => MusicRequest::Stop { fade },
    });
    let voices: Vec<MusicVoice> = saved
        .voices
        .into_iter()
        .map(|voice| MusicVoice {
            sound: load(world, voice.sound),
            fade: voice.fade.0,
            target: voice.fade.1,
            rate: voice.fade.2,
            serial: voice.serial,
            since_built: voice.since_built,
            position: voice.position,
        })
        .collect();
    for voice in voices {
        world.spawn((Name::new("Music"), voice));
    }
    let mut deck = world.resource_mut::<MusicDeck>();
    deck.request = request;
    (deck.duck.db, deck.duck.target, deck.duck.rate) = saved.duck;
    deck.status = saved.status;
    deck.next_serial = saved.next_serial;
}

/// `value` moved toward `target` by `rate` per second over `dt`. An infinite
/// rate is a cut.
fn ramp(value: f32, target: f32, rate: f32, dt: f32) -> f32 {
    if rate.is_infinite() {
        return target;
    }
    let step = rate * dt;
    if value < target {
        (value + step).min(target)
    } else {
        (value - step).max(target)
    }
}

/// The speed that covers `distance` in `fade`. A zero fade is a cut.
fn rate_over(distance: f32, fade: Duration) -> f32 {
    let seconds = fade.as_secs_f32();
    if seconds > 0.0 {
        distance / seconds
    } else {
        f32::INFINITY
    }
}

/// The amplitude of a fade at `progress`. A quarter sine, so the outgoing and
/// the incoming track of a crossfade sum to constant power: two unrelated
/// tracks on a linear ramp dip 3 dB in the middle.
fn equal_power(progress: f32) -> f32 {
    (progress.clamp(0.0, 1.0) * FRAC_PI_2).sin()
}

/// A music voice's pre-master gain.
fn music_gain(voice: &MusicVoice, clip_gain: f32, duck: f32, bus_gain: f32) -> f32 {
    clip_gain * SoundCategoryType::Music.spec().level() * equal_power(voice.fade) * duck * bus_gain
}

/// Apply the deck's pending [`MusicDeck::play`] or [`MusicDeck::stop`].
pub(crate) fn apply_music_requests(
    mut commands: Commands,
    mut deck: ResMut<MusicDeck>,
    mut q_voices: Query<(Entity, &mut MusicVoice)>,
) {
    let Some(request) = deck.request.take() else {
        return;
    };
    match request {
        MusicRequest::Play { track, fade } => {
            if q_voices
                .iter()
                .any(|(_, voice)| voice.is_current() && voice.sound == track)
            {
                return;
            }
            let rate = rate_over(1.0, fade);
            let revived = q_voices
                .iter()
                .filter(|(_, voice)| voice.sound == track)
                .max_by_key(|(_, voice)| voice.serial)
                .map(|(entity, _)| entity);
            let mut outgoing: Vec<(u64, Entity)> = Vec::new();
            for (entity, mut voice) in &mut q_voices {
                if Some(entity) == revived {
                    voice.target = 1.0;
                } else {
                    voice.target = 0.0;
                    outgoing.push((voice.serial, entity));
                }
                voice.rate = rate;
            }
            outgoing.sort_unstable();
            if let Some((_, older)) = outgoing.split_last() {
                for (_, entity) in older {
                    commands.entity(*entity).try_despawn();
                }
            }
            if revived.is_some() {
                return;
            }
            let serial = deck.next_serial;
            deck.next_serial += 1;
            commands.spawn((
                Name::new("Music"),
                MusicVoice {
                    sound: track,
                    fade: 0.0,
                    target: 1.0,
                    rate,
                    serial,
                    since_built: None,
                    position: Duration::ZERO,
                },
            ));
        }
        MusicRequest::Stop { fade } => {
            let rate = rate_over(1.0, fade);
            for (_, mut voice) in &mut q_voices {
                voice.target = 0.0;
                voice.rate = rate;
            }
        }
    }
}

/// Build the player of every music voice whose clip is measured. A voice
/// whose clip is not measured yet waits: playback applies the loudness gain.
/// A voice a Load brought back starts at its saved place in the song.
pub(crate) fn start_music_voices(
    mut commands: Commands,
    mixer: Mixer,
    loudness: Option<Res<SoundLoudness>>,
    deck: Res<MusicDeck>,
    mut q_new: Query<(Entity, &mut MusicVoice), Without<AudioPlayer>>,
) {
    let bus_gain = mixer.bus_gain(SoundBus::Music);
    for (entity, mut voice) in &mut q_new {
        let Some(clip) = loudness
            .as_deref()
            .and_then(|table| table.get(&voice.sound))
        else {
            continue;
        };
        let gain = music_gain(&voice, clip.gain(), deck.duck.gain(), bus_gain);
        let mut player = voice_player(&voice.sound, PlaybackMode::Once, 1.0, false, gain);
        if voice.position > Duration::ZERO {
            player.1.start_position = Some(voice.position);
        }
        commands.entity(entity).try_insert(player);
        // A voice a Load brought back keeps the wait it had.
        voice.since_built.get_or_insert(Duration::ZERO);
    }
}

/// Run every music voice's fade and the duck, write the sink gains, retire
/// what has faded out or played to its end, and set the deck's status.
pub(crate) fn drive_music_voices(
    mut commands: Commands,
    time: Res<Time<Real>>,
    mixer: Mixer,
    loudness: Option<Res<SoundLoudness>>,
    mut deck: ResMut<MusicDeck>,
    mut q_voices: Query<(
        Entity,
        &mut MusicVoice,
        Option<&mut AudioSink>,
        Option<&mut VoiceMix>,
    )>,
) {
    let dt = time.delta_secs();
    let real_dt = time.delta();
    deck.duck.step(dt);
    let duck = deck.duck.gain();
    let bus_gain = mixer.bus_gain(SoundBus::Music);
    let master = mixer.master_gain();
    let mut current = None;
    for (entity, mut voice, sink, voice_mix) in &mut q_voices {
        voice.fade = ramp(voice.fade, voice.target, voice.rate, dt);
        if let Some(since_built) = &mut voice.since_built {
            *since_built += real_dt;
            voice.position = match &sink {
                Some(sink) => sink.position(),
                None => voice.position + real_dt,
            };
        }
        let faded_out = !voice.is_current() && voice.fade <= 0.0;
        let ended = sink.as_ref().is_some_and(|sink| sink.empty());
        if faded_out || ended {
            commands.entity(entity).try_despawn();
            if ended && voice.is_current() {
                current = Some(MusicDeckStatusType::Ended);
            }
            continue;
        }
        if voice.is_current() {
            current = Some(if sink.is_some() {
                MusicDeckStatusType::Playing
            } else if voice
                .since_built
                .is_some_and(|since_built| since_built >= MUSIC_SINK_GRACE)
            {
                MusicDeckStatusType::NoOutput
            } else {
                MusicDeckStatusType::Starting
            });
        }
        let Some(clip) = loudness
            .as_deref()
            .and_then(|table| table.get(&voice.sound))
        else {
            continue;
        };
        let gain = music_gain(&voice, clip.gain(), duck, bus_gain);
        let resolved = VoiceMix {
            level: gain,
            gain,
            channel_gains: [gain; 2],
            emitter: None,
            spatial: false,
            looping: false,
            speed: 1.0,
            capped: false,
            paused: false,
        };
        if let Some(mut voice_mix) = voice_mix {
            voice_mix.set_if_neq(resolved);
        } else {
            commands.entity(entity).try_insert(resolved);
        }
        if let Some(mut sink) = sink {
            sink.set_volume(Volume::Linear(gain * master));
        }
    }
    let status = match current {
        Some(status) => status,
        None if deck.status == MusicDeckStatusType::Ended => MusicDeckStatusType::Ended,
        None => MusicDeckStatusType::Idle,
    };
    if status == MusicDeckStatusType::NoOutput && !deck.no_output_logged {
        info!("nova audio: music has no output device; the deck holds its track");
        deck.no_output_logged = true;
    }
    deck.status = status;
}
