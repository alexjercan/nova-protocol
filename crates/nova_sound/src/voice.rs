//! The engine's one playback path.
//!
//! Every sound in the game is a voice entity, and this file is the ONLY place
//! an `AudioPlayer` is constructed - pinned by
//! `the_engine_is_the_only_place_an_audio_player_is_built`, which reads every
//! Rust source in the workspace. A category sound is a [`SoundVoice`] the
//! engine spawns from a [`PlaySound`](super::PlaySound) or a
//! [`SoundLoop`](super::SoundLoop); a music track is a
//! [`MusicVoice`](super::MusicVoice) the [`MusicDeck`](super::MusicDeck)
//! spawns, and its player is built here too.
//!
//! What the engine owns, so no caller re-implements it: the file's loudness
//! gain, the category level, the bus gain, the distance fade, the stereo
//! placement, a loop's release once its source idles, the freeze behind a
//! paused sim, the silence when a scenario unloads, and the cap on how many
//! positional loops or one-shots may sound at once. It ducks drives and RCS
//! under foreground warnings and comms.

use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};

use bevy::{
    audio::{AudioSinkPlayback, PlaybackMode, SpatialAudioSink, Volume},
    prelude::*,
};
use nova_events::prelude::Meters;

use super::{
    bus::Mixer,
    category::{db_to_gain, SoundBus, SoundCategoryType},
    listener::{resolve_hearing, Hearing, SoundListenerAnchor},
    loudness::{ClipLoudness, SoundLoudness},
    mixing::{SfxListenerMarker, SFX_AUDIBLE_THRESHOLD},
    play::{SoundLoop, SoundVoice, VoiceGroup, VoicePlace},
    spatial::{emitter_point, pan_compensation, pan_gains},
};

/// How many positional LOOPS may sound at once.
///
/// Loops are per-source (every burning ship has its own), so a busy scene
/// could otherwise open a sink for every thruster in it. The highest-priority,
/// loudest voices keep playing and the rest are held at silence - they stay
/// alive and are re-ranked every frame, so a ship that closes the range fades
/// back in rather than restarting.
pub const MAX_EFFECT_LOOP_VOICES: usize = 8;

/// How much louder a silent loop must be than the one it would displace before
/// the cap trades them.
///
/// The cap is a RANK, so two ships drifting past each other at the boundary
/// swap places on any wobble in the range. A capped voice STOPS its sink, so a
/// swap is a transport change, and the boundary needs a band. A sounding voice
/// is ranked as if it were this much louder, which is what keeps a tie from
/// chattering.
const VOICE_CAP_HYSTERESIS: f32 = 1.15;

/// How long a loop at the top of its category's dB range takes to fall silent
/// once its owner reports zero intensity, in seconds.
///
/// The ramp is one slope for every loop: the whole range over this time. A
/// quieter loop is silent sooner, so a tapped source never rings longer than a
/// held one. The time is short so the sound ends with the key that held it,
/// and not zero because a loop cut from full level on one volume write
/// clicks.
pub const LOOP_RELEASE_SECONDS: f32 = 0.12;

const BED_DUCK_DB: f32 = 4.0;
const BED_DUCK_ATTACK: f32 = 0.02;
const BED_DUCK_RELEASE: f32 = 0.16;

/// A loop voice's release: the ramp to silence after its owner's intensity
/// falls to zero.
///
/// The gains here are the loop's intensity gain
/// ([`SoundCategory::intensity_gain`](super::SoundCategory::intensity_gain)),
/// so the distance fade, the bus and the master still apply live to a
/// releasing voice. The default is no release: the voice sounds at its
/// owner's intensity.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct LoopRelease {
    /// The gain the loop sounded at on the last frame: where a release
    /// starts.
    sounded: f32,
    /// What is left of the ramp. Zero when no release runs.
    tail: f32,
}

impl LoopRelease {
    /// The state one frame of `dt` seconds on, for a loop whose intensity
    /// maps to the gain `target` this frame.
    fn step(self, target: f32, dt: f32) -> Self {
        // An idle source starts the ramp from the gain the loop last sounded
        // at. A working source lets an older ramp run out under it.
        let from = if target > 0.0 {
            self.tail
        } else {
            self.tail.max(self.sounded)
        };
        let tail = (from - dt / LOOP_RELEASE_SECONDS).max(0.0);
        Self {
            sounded: target.max(tail),
            tail,
        }
    }

    /// The gain the loop sounds at this frame: its intensity's `target`, or
    /// the ramp while that is louder. A source that relights inside its own
    /// release therefore never steps down.
    fn gain(self, target: f32) -> f32 {
        target.max(self.tail)
    }
}

/// Marks every engine voice. Required by [`SoundVoice`] and
/// [`MusicVoice`](super::MusicVoice), so the passes can keep their pose reads
/// off the voices they move.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct VoiceMarker;

/// What a voice's place resolves to this frame.
enum VoicePoint {
    /// Not placed in the world.
    Unplaced,
    /// A world point.
    At(Vec3),
    /// The followed entity is gone.
    Lost,
}

/// The engine's resolved mix for one voice in the current frame.
///
/// Capture tooling reads this instead of reproducing the engine's private
/// placement and voice-cap policy. [`gain`](Self::gain) and
/// [`channel_gains`](Self::channel_gains) exclude master volume so a muted
/// capture run still records the authored mix; apply
/// [`capped`](Self::capped) and [`paused`](Self::paused) as silence with the
/// playhead held.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct VoiceMix {
    /// The level before pan compensation, including the distance fade and bed duck.
    pub level: f32,
    /// Pre-master sink gain, including pan compensation.
    pub gain: f32,
    /// Pre-master `[left, right]` amplitude that reaches each output channel.
    ///
    /// A flat voice has [`gain`](Self::gain) on both channels, applied to the
    /// sample's own channels. A positional voice has `gain` times the
    /// [`pan_gains`] of its bearing, and its spatial sink applies them to the
    /// sum of the sample's channels.
    pub channel_gains: [f32; 2],
    /// Where the spatial emitter is parked: the bearing at
    /// [`SPATIAL_EMITTER_RADIUS`](super::SPATIAL_EMITTER_RADIUS) around the
    /// engine's fixed ears at the origin. `None` for a flat voice.
    pub emitter: Option<Vec3>,
    /// Whether the voice plays through a spatial sink, which sums the
    /// sample's channels before it pans.
    pub spatial: bool,
    /// Whether the voice loops.
    pub looping: bool,
    /// Positive playback speed after the engine's clamp.
    pub speed: f32,
    /// Whether the loop cap is holding this voice silent.
    pub capped: bool,
    /// Whether a frozen sim holds this world voice's sink paused.
    pub paused: bool,
}

/// The mix decision for one voice this frame.
struct VoicePlacement {
    /// The intended amplitude BEFORE the pan compensation. This is what "how
    /// loud is this" means - the audible-threshold gate and the voice-cap
    /// ranking both read it.
    level: f32,
    /// The sink gain: [`Self::level`] with the pan compensation folded in.
    gain: f32,
    /// [`Self::gain`] times the spatial sink's per-ear factors.
    channel_gains: [f32; 2],
    /// Where to park the spatial emitter, or `None` for a non-positional voice.
    emitter: Option<Vec3>,
}

impl VoicePlacement {
    /// A non-positional placement at `level`.
    fn flat(level: f32) -> Self {
        Self {
            level,
            gain: level,
            channel_gains: [level; 2],
            emitter: None,
        }
    }

    /// A positional placement at `level` from `source`.
    fn placed(level: f32, hearing: &Hearing, source: Vec3) -> Self {
        let bearing = hearing.bearing(source);
        let gain = level * pan_compensation(bearing);
        let (left, right) = pan_gains(bearing);
        Self {
            level,
            gain,
            channel_gains: [gain * left, gain * right],
            emitter: Some(emitter_point(bearing)),
        }
    }
}

/// Mix one category voice: the clip's loudness gain, the category level, the
/// loop intensity and its release, the bus gain, the distance fade and the
/// pan.
///
/// An [`SoundBus::Effect`] voice with no listener or no place is silent: there
/// is no flat fallback for a sound that happens in the world.
fn place_sound(
    voice: &SoundVoice,
    clip_gain: f32,
    bus_gain: f32,
    hearing: Option<&Hearing>,
    point: &VoicePoint,
) -> VoicePlacement {
    let spec = voice.category.spec();
    let intensity = if voice.looping {
        voice.release.gain(spec.intensity_gain(voice.intensity))
    } else {
        1.0
    };
    let base = clip_gain * spec.level() * intensity * bus_gain;
    if spec.bus == SoundBus::Ui {
        return VoicePlacement::flat(base);
    }
    let (VoicePoint::At(source), Some(hearing)) = (point, hearing) else {
        return VoicePlacement::flat(0.0);
    };
    let level = base * spec.distance_fade(Meters::from_engine(hearing.distance(*source)));
    VoicePlacement::placed(level, hearing, *source)
}

/// The `AudioPlayer` bundle for one voice. THE constructor - see the module
/// doc. A category loop plays in `Loop` and a one-shot in `Despawn`; a music
/// track plays in `Once`, so its sink outlives the clip and tells the deck
/// the track ended.
pub(crate) fn voice_player(
    handle: &Handle<AudioSource>,
    mode: PlaybackMode,
    speed: f32,
    spatial: bool,
    gain: f32,
) -> (AudioPlayer, PlaybackSettings) {
    (
        AudioPlayer(handle.clone()),
        PlaybackSettings {
            mode,
            // WITHOUT the master: bevy's `audio_output` multiplies
            // `GlobalVolume` in once at sink creation. Every later write goes
            // through `Mixer::master_gain`, which folds it back in by hand.
            volume: Volume::Linear(gain.max(0.0)),
            // Rodio does not accept a non-positive playback rate.
            speed: speed.max(f32::MIN_POSITIVE),
            spatial,
            ..default()
        },
    )
}

/// One voice as the passes see it.
struct VoiceView<'a> {
    handle: &'a Handle<AudioSource>,
    looping: bool,
    speed: f32,
    spatial: bool,
    /// On the world track: frozen with the sim, retired when play ends.
    world: bool,
}

impl<'a> VoiceView<'a> {
    fn of(voice: &'a SoundVoice) -> Self {
        let effect = voice.category.bus() == SoundBus::Effect;
        Self {
            handle: &voice.sound,
            looping: voice.looping,
            speed: voice.rate,
            spatial: effect,
            world: effect,
        }
    }
}

/// The pose reads every pass shares: the listener and the voices' sources.
type PoseQuery<'w, 's> = Query<'w, 's, &'static GlobalTransform, Without<VoiceMarker>>;
/// The marked camera.
type CameraQuery<'w, 's> =
    Query<'w, 's, &'static GlobalTransform, (With<SfxListenerMarker>, Without<VoiceMarker>)>;
/// The player's ship.
type AnchorQuery<'w, 's> =
    Query<'w, 's, &'static GlobalTransform, (With<SoundListenerAnchor>, Without<VoiceMarker>)>;

fn hearing(q_camera: &CameraQuery, q_anchor: &AnchorQuery) -> Option<Hearing> {
    resolve_hearing(q_camera.iter().next(), q_anchor.iter().next())
}

/// Mix a voice once its clip loudness is known.
fn place(
    voice: &SoundVoice,
    mixer: &Mixer,
    clip: ClipLoudness,
    hearing: Option<&Hearing>,
    q_pose: &PoseQuery,
) -> VoicePlacement {
    let point = match voice.place {
        VoicePlace::Ui => VoicePoint::Unplaced,
        VoicePlace::At(point) => VoicePoint::At(point),
        VoicePlace::Follow(entity) => follow(entity, q_pose),
    };
    let bus_gain = mixer.bus_gain(voice.category.bus());
    place_sound(voice, clip.gain(), bus_gain, hearing, &point)
}

fn follow(entity: Entity, q_pose: &PoseQuery) -> VoicePoint {
    match q_pose.get(entity) {
        Ok(pose) => VoicePoint::At(pose.translation()),
        Err(_) => VoicePoint::Lost,
    }
}

/// How long a one-shot may wait for a sink before the engine gives up on it.
///
/// Bevy only opens a sink when there IS an audio device and the clip has
/// loaded; with neither - a headless probe run, a CI box, a clip that failed to
/// load - it leaves the entity queued and `PlaybackMode::Despawn` never fires.
/// A category one-shot also waits for its clip's loudness measure. Nothing else
/// would ever retire that voice. Loops are exempt: their owner stops them.
const ONE_SHOT_SINK_GRACE: Duration = Duration::from_secs(2);

/// When a one-shot began waiting for its sink. See [`ONE_SHOT_SINK_GRACE`].
///
/// Real time, not virtual: a cue fired into a paused world is still waiting.
#[derive(Component)]
pub(super) struct AwaitingSink(pub(super) Duration);

/// Where in its clip a one-shot starts: zero for a new cue, the place a save
/// kept for a restored one. Every one-shot carries it, so a loaded voice is
/// made of the same components as the voice it was saved from.
#[derive(Component, Debug, Clone, Copy)]
pub(super) struct VoiceStartAt(pub(super) Duration);

/// Run every loop's release ramp one frame. See [`LoopRelease`].
///
/// On the real clock: a sink plays on it, and an interface loop plays through
/// a frozen sim, where the virtual clock stands still.
pub(super) fn ramp_loop_releases(time: Res<Time<Real>>, mut q_voices: Query<&mut SoundVoice>) {
    let dt = time.delta_secs();
    for mut voice in &mut q_voices {
        if !voice.looping {
            continue;
        }
        let target = voice.category.spec().intensity_gain(voice.intensity);
        voice.release = voice.release.step(target, dt);
    }
}

/// A started one-shot's nominal transport when no output device provides a sink.
#[derive(Component)]
pub(super) struct OneShotPlayback {
    started: Duration,
    seconds: f64,
}

impl OneShotPlayback {
    fn playing(
        &self,
        now: Duration,
        sink: Option<&AudioSink>,
        spatial: Option<&SpatialAudioSink>,
    ) -> bool {
        if let Some(sink) = sink {
            return !sink.empty();
        }
        if let Some(sink) = spatial {
            return !sink.empty();
        }
        now.saturating_sub(self.started).as_secs_f64() < self.seconds
    }
}

struct ReadyVoice<'a> {
    entity: Entity,
    voice: &'a SoundVoice,
    offset: Duration,
    length: Duration,
    placement: VoicePlacement,
}

impl ReadyVoice<'_> {
    fn start(self, commands: &mut Commands, now: Duration) {
        let view = VoiceView::of(self.voice);
        let mode = if view.looping {
            PlaybackMode::Loop
        } else {
            PlaybackMode::Despawn
        };
        let (player, mut settings) = voice_player(
            view.handle,
            mode,
            view.speed,
            view.spatial,
            self.placement.gain,
        );
        let mut entity = commands.entity(self.entity);
        if !view.looping {
            settings.start_position = (!self.offset.is_zero()).then_some(self.offset);
            entity.try_insert(OneShotPlayback {
                started: now,
                seconds: self.length.saturating_sub(self.offset).as_secs_f64()
                    / f64::from(settings.speed),
            });
        }
        entity.try_insert((
            player,
            settings,
            GlobalTransform::from_translation(self.placement.emitter.unwrap_or_default()),
        ));
    }
}

pub(super) type ActiveOneShots<'w, 's> = Query<
    'w,
    's,
    (
        &'static SoundVoice,
        &'static OneShotPlayback,
        Option<&'static AudioSink>,
        Option<&'static SpatialAudioSink>,
    ),
>;

/// Open players for ready voices. Count already playing one-shots before
/// ranking new ones so a busy category does not interrupt an admitted cue.
pub(super) fn start_sfx_voices(
    mut commands: Commands,
    mixer: Mixer,
    loudness: Option<Res<SoundLoudness>>,
    time: Res<Time<Real>>,
    play: Res<Time<Virtual>>,
    q_active: ActiveOneShots,
    q_new: Query<(Entity, &SoundVoice, Option<&VoiceStartAt>), Without<AudioPlayer>>,
    q_camera: CameraQuery,
    q_anchor: AnchorQuery,
    q_pose: PoseQuery,
) {
    let Some(loudness) = loudness else {
        return;
    };
    let hearing = hearing(&q_camera, &q_anchor);
    // World voices stop behind pause. An output-less run uses the matching
    // clock for expiry, so the two-second sink grace does not take a slot.
    let now = |category: SoundCategoryType| match category.bus() {
        SoundBus::Effect => play.elapsed(),
        SoundBus::Ui | SoundBus::Music => time.elapsed(),
    };
    let mut admitted = HashMap::<SoundCategoryType, usize>::new();
    let mut limited = Vec::new();
    for (entity, voice, start) in &q_new {
        let view = VoiceView::of(voice);
        if view.world && !view.looping && hearing.is_none() {
            debug!("nova audio: dropped a world one-shot: no listener");
            commands.entity(entity).try_despawn();
            continue;
        }
        let Some(clip) = loudness.get(&voice.sound) else {
            continue;
        };
        let placement = place(voice, &mixer, clip, hearing.as_ref(), &q_pose);
        let offset = start.map_or(Duration::ZERO, |start| start.0);
        if !view.looping && (placement.level < SFX_AUDIBLE_THRESHOLD || offset >= clip.duration) {
            commands.entity(entity).try_despawn();
            continue;
        }
        let ready = ReadyVoice {
            entity,
            voice,
            offset,
            length: clip.duration,
            placement,
        };
        if !view.looping && voice.category.spec().one_shot_budget.is_some() {
            limited.push(ready);
        } else {
            ready.start(&mut commands, now(voice.category));
        }
    }
    if limited.is_empty() {
        return;
    }
    for (voice, playback, sink, spatial) in &q_active {
        if voice.category.spec().one_shot_budget.is_some()
            && playback.playing(now(voice.category), sink, spatial)
        {
            *admitted.entry(voice.category).or_default() += 1;
        }
    }
    limited.sort_unstable_by(|a, b| {
        b.placement
            .level
            .total_cmp(&a.placement.level)
            .then(a.voice.started.cmp(&b.voice.started))
            .then(a.entity.cmp(&b.entity))
    });
    for ready in limited {
        let category = ready.voice.category;
        let budget = category
            .spec()
            .one_shot_budget
            .expect("only limited voices wait here");
        let count = admitted.entry(category).or_default();
        if *count >= usize::from(budget.get()) {
            commands.entity(ready.entity).try_despawn();
        } else {
            *count += 1;
            ready.start(&mut commands, now(category));
        }
    }
}

/// Retire a one-shot that never got a sink.
///
/// The counterpart to `PlaybackMode::Despawn`, which only fires for a voice
/// that actually played. See [`ONE_SHOT_SINK_GRACE`] for what leaves one
/// stranded. A voice that DID get its sink leaves this query the moment bevy
/// inserts it, so the grace period never truncates a playing cue.
pub(super) fn retire_unplayable_one_shots(
    mut commands: Commands,
    time: Res<Time<Real>>,
    q_waiting: Query<(Entity, &AwaitingSink), (Without<AudioSink>, Without<SpatialAudioSink>)>,
) {
    for (entity, waiting) in &q_waiting {
        if time.elapsed().saturating_sub(waiting.0) >= ONE_SHOT_SINK_GRACE {
            // try_despawn, like every other write to a voice here: the entity
            // is scenario-scoped and the teardown behind a Retry can despawn it
            // in the same flush this sweep retires it in.
            commands.entity(entity).try_despawn();
        }
    }
}

/// One positional loop, as the cap ranks it.
#[derive(Clone, Copy, Debug)]
struct LoopRank {
    priority: u8,
    level: f32,
    /// Where it sounds from, which breaks a tie on level: a Load numbers
    /// entities differently, so the entity alone would pick another voice.
    place: Vec3,
    entity: Entity,
}

/// On a positional loop that held a slot under the cap last frame, so the
/// boundary pair has to separate before they trade
/// ([`VOICE_CAP_HYSTERESIS`]). A world save keeps it by the loop's owner.
#[derive(Component, Clone, Copy, Debug)]
pub(super) struct CapIncumbent;

/// Re-mix every playing voice: its gains, its distance, its bearing, its
/// playback rate, and whether its sink runs at all.
///
/// Runs every frame rather than at spawn because a voice's mix is a function of
/// two things that both move - the source and the listener - so a cue that only
/// panned where it started would swing wrong the moment the camera turned.
///
/// A voice the cap silences is PAUSED, not merely turned down: an open sink
/// mixes its silence into every audio callback, and ~200 of those is the whole
/// of the underrun noise a crowded scene generates. It resumes where it
/// stopped rather than where it would have got to, which is why the loops this
/// applies to are hums and hisses and not tonal material.
pub(super) fn drive_sfx_voices(
    mut commands: Commands,
    mixer: Mixer,
    loudness: Option<Res<SoundLoudness>>,
    freeze: Option<Res<SoundFreeze>>,
    time: Res<Time<Real>>,
    mut bed_duck: Local<f32>,
    q_incumbents: Query<Entity, (With<CapIncumbent>, With<VoiceMarker>)>,
    q_camera: CameraQuery,
    q_anchor: AnchorQuery,
    q_pose: PoseQuery,
    mut q_voices: Query<
        (
            Entity,
            &SoundVoice,
            &mut GlobalTransform,
            Option<&OneShotPlayback>,
            Option<&mut AudioSink>,
            Option<&mut SpatialAudioSink>,
            Option<&mut PlaybackSettings>,
            Option<&mut VoiceMix>,
        ),
        With<VoiceMarker>,
    >,
) {
    let Some(loudness) = loudness else {
        return;
    };
    let hearing = hearing(&q_camera, &q_anchor);
    let mut foreground = false;
    let mut engines = false;
    let sounding: HashSet<Entity> = q_incumbents.iter().collect();
    let mut placements: HashMap<Entity, VoicePlacement> = HashMap::new();
    let mut grouped: HashMap<(AssetId<AudioSource>, VoiceGroup), (u8, Vec<LoopRank>)> =
        HashMap::new();
    let mut loose: Vec<LoopRank> = Vec::new();
    // A loop its owner has turned down to nothing, once its release has run
    // out, holds its sink instead of mixing silence, and takes no slot under
    // the cap.
    let mut silenced = HashSet::new();
    for (entity, voice, _, playback, sink, spatial, ..) in &q_voices {
        let Some(clip) = loudness.get(&voice.sound) else {
            continue;
        };
        let placement = place(voice, &mixer, clip, hearing.as_ref(), &q_pose);
        let audible = placement.level >= SFX_AUDIBLE_THRESHOLD;
        engines |= audible && engine_bed(voice.category);
        foreground |= audible
            && matches!(
                voice.category,
                SoundCategoryType::Alarm | SoundCategoryType::Comms
            )
            && playback.is_some_and(|playback| playback.playing(time.elapsed(), sink, spatial));
        let view = VoiceView::of(voice);
        if view.looping && placement.level < SFX_AUDIBLE_THRESHOLD {
            silenced.insert(entity);
        } else if view.looping && view.spatial {
            let spec = voice.category.spec();
            grouped
                .entry((voice.sound.id(), voice.group))
                .or_insert_with(|| (spec.max_voices, Vec::new()))
                .1
                .push(LoopRank {
                    priority: spec.priority,
                    level: placement.level,
                    place: placement.emitter.unwrap_or(Vec3::ZERO),
                    entity,
                });
        }
        placements.insert(entity, placement);
    }
    for (max_voices, mut ranks) in grouped.into_values() {
        let over = loops_over_the_cap(&mut ranks, &sounding, usize::from(max_voices));
        loose.extend(
            ranks
                .into_iter()
                .filter(|rank| !over.contains(&rank.entity)),
        );
        silenced.extend(over);
    }
    silenced.extend(loops_over_the_cap(
        &mut loose,
        &sounding,
        MAX_EFFECT_LOOP_VOICES,
    ));
    let next: HashSet<Entity> = loose
        .iter()
        .map(|rank| rank.entity)
        .filter(|entity| !silenced.contains(entity))
        .collect();
    for entity in sounding.difference(&next) {
        commands.entity(*entity).try_remove::<CapIncumbent>();
    }
    for entity in next.difference(&sounding) {
        commands.entity(*entity).try_insert(CapIncumbent);
    }
    // While the sim is frozen `pause_world_voices` owns every world sink, and
    // the cap must not argue with it: a capped voice is already stopped, and
    // resuming one behind a pause overlay would be a loop playing through a
    // stopped world. The RANKING still runs, so the frame the overlay closes
    // resumes exactly the voices that should sound.
    let frozen = freeze.is_some_and(|freeze| freeze.0);
    *bed_duck = if engines && !frozen {
        next_bed_duck(*bed_duck, foreground, time.delta_secs())
    } else {
        0.0
    };
    let duck_gain = db_to_gain(-*bed_duck);
    let master = mixer.master_gain();

    for (entity, voice, mut pose, _, sink, spatial_sink, settings, voice_mix) in &mut q_voices {
        let Some(placement) = placements.get(&entity) else {
            continue;
        };
        let view = VoiceView::of(voice);
        let capped = silenced.contains(&entity);
        let bed = engine_bed(voice.category);
        let gain_scale = if bed { duck_gain } else { 1.0 };
        // Rodio does not accept a non-positive playback rate, and the owner of
        // a loop writes this field every frame.
        let speed = view.speed.max(f32::MIN_POSITIVE);
        let resolved = VoiceMix {
            level: placement.level * gain_scale,
            gain: placement.gain * gain_scale,
            channel_gains: placement.channel_gains.map(|gain| gain * gain_scale),
            emitter: placement.emitter,
            spatial: view.spatial,
            looping: view.looping,
            speed,
            capped,
            paused: frozen && view.world,
        };
        if let Some(mut voice_mix) = voice_mix {
            voice_mix.set_if_neq(resolved);
        } else {
            commands.entity(entity).try_insert(resolved);
        }
        let audible_gain = if capped { 0.0 } else { resolved.gain };
        if let (true, Some(mut settings)) =
            (bed && sink.is_none() && spatial_sink.is_none(), settings)
        {
            settings.volume = Volume::Linear(audible_gain);
        }
        let gain = audible_gain * master;
        if let Some(emitter) = placement.emitter {
            *pose = GlobalTransform::from_translation(emitter);
        }
        if let Some(mut sink) = sink {
            sink.set_volume(Volume::Linear(gain));
            sink.set_speed(speed);
            if !frozen {
                hold_sink(&*sink, capped);
            }
        }
        if let Some(mut sink) = spatial_sink {
            sink.set_volume(Volume::Linear(gain));
            sink.set_speed(speed);
            if !frozen {
                hold_sink(&*sink, capped);
            }
        }
    }
}

fn engine_bed(category: SoundCategoryType) -> bool {
    matches!(category, SoundCategoryType::Drive | SoundCategoryType::Rcs)
}

/// Mix attenuation in dB. Use the same slope when a cue interrupts the release.
fn next_bed_duck(db: f32, foreground: bool, delta_secs: f32) -> f32 {
    if foreground {
        (db + BED_DUCK_DB * delta_secs / BED_DUCK_ATTACK).min(BED_DUCK_DB)
    } else {
        (db - BED_DUCK_DB * delta_secs / BED_DUCK_RELEASE).max(0.0)
    }
}

/// Stop a capped sink, or let it run again. Guarded both ways: this is read
/// once per voice per frame, and the flag is cheaper than the call.
fn hold_sink(sink: &impl AudioSinkPlayback, held: bool) {
    if held == sink.is_paused() {
        return;
    }
    if held {
        sink.pause();
    } else {
        sink.play();
    }
}

/// Which loops must hold silence this frame, given a cap of `cap` and which of
/// them are `sounding` already.
///
/// A RANK, not a level threshold. A formation of identical ships at identical
/// range ties on level, and a threshold lets the whole tie through - losing the
/// cap in precisely the crowded scene it exists for. Priority ranks first,
/// then level; the place, then the entity, breaks the tie, so the same
/// voices keep sounding frame to frame instead of trading places.
///
/// A sounding voice ranks with [`VOICE_CAP_HYSTERESIS`] applied, so the
/// boundary pair has to actually separate before their sinks trade transport
/// state. The cap itself is exact either way: the count that sounds is the
/// same, only which voices they are is sticky.
fn loops_over_the_cap(
    loops: &mut [LoopRank],
    sounding: &HashSet<Entity>,
    cap: usize,
) -> HashSet<Entity> {
    if loops.len() <= cap {
        return HashSet::new();
    }
    let level = |rank: &LoopRank| {
        if sounding.contains(&rank.entity) {
            rank.level * VOICE_CAP_HYSTERESIS
        } else {
            rank.level
        }
    };
    loops.sort_by(|a, b| {
        b.priority
            .cmp(&a.priority)
            .then(level(b).total_cmp(&level(a)))
            .then(a.place.x.total_cmp(&b.place.x))
            .then(a.place.y.total_cmp(&b.place.y))
            .then(a.place.z.total_cmp(&b.place.z))
            .then(a.entity.cmp(&b.entity))
    });
    loops[cap..].iter().map(|rank| rank.entity).collect()
}

/// Whether the sim is frozen, so every WORLD voice is held paused.
///
/// The engine's one hook into game state. The engine does not know the game's
/// states: whoever freezes the world runs [`pause_world_voices`] on the way in
/// and [`resume_world_voices`] on the way out (`nova_gameplay` does, on every
/// frozen `PauseStates` variant), and those two set this. The per-frame pass
/// reads it so the cap never resumes a voice behind the freeze and the capture
/// hears world voices as [`VoiceMix::paused`].
#[derive(Resource, Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct SoundFreeze(pub bool);

/// The world-voice sinks, for the freeze and the stop.
type WorldSinkQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static SoundVoice,
        Option<&'static AudioSink>,
        Option<&'static SpatialAudioSink>,
    ),
>;

/// Freeze the WORLD voices while the sim is frozen (the pause overlay or the
/// Tab ship computer). Audio sinks do not follow `Time<Virtual>`, so without
/// this a loop keeps roaring at its last volume behind a stopped world.
///
/// Interface voices play THROUGH the freeze, by bus rather than by a guard:
/// the interface is what the player is looking at while the world is stopped.
pub fn pause_world_voices(mut freeze: ResMut<SoundFreeze>, q_voices: WorldSinkQuery) {
    freeze.set_if_neq(SoundFreeze(true));
    for (voice, sink, spatial_sink) in &q_voices {
        if !VoiceView::of(voice).world {
            continue;
        }
        if let Some(sink) = sink {
            sink.pause();
        }
        if let Some(sink) = spatial_sink {
            sink.pause();
        }
    }
}

/// Unfreeze what [`pause_world_voices`] stopped.
pub fn resume_world_voices(mut freeze: ResMut<SoundFreeze>, q_voices: WorldSinkQuery) {
    freeze.set_if_neq(SoundFreeze(false));
    for (voice, sink, spatial_sink) in &q_voices {
        if !VoiceView::of(voice).world {
            continue;
        }
        if let Some(sink) = sink {
            sink.play();
        }
        if let Some(sink) = spatial_sink {
            sink.play();
        }
    }
}

/// Retire every world voice when gameplay ends, and silence every world
/// [`SoundLoop`].
///
/// A loop's level is only driven inside a scenario-gated set, so between one
/// scenario ending and the next becoming live the last engine hum would keep
/// roaring at its final level through the whole load. Its voice comes back
/// silent and waits for its owner to raise it again. Interface voices and
/// loops are left alone: they belong to the UI that spawned them and are torn
/// down with it.
pub fn stop_world_voices(
    mut commands: Commands,
    q_voices: Query<(Entity, &SoundVoice)>,
    mut q_loops: Query<&mut SoundLoop>,
) {
    for (entity, voice) in &q_voices {
        if VoiceView::of(voice).world {
            // try_despawn: this runs on the way out of a scenario, which is
            // exactly when the scoped sweep is despawning the same voices.
            commands.entity(entity).try_despawn();
        }
    }
    for mut sound_loop in &mut q_loops {
        if sound_loop.category.bus() == SoundBus::Effect {
            sound_loop.intensity = 0.0;
        }
    }
}
