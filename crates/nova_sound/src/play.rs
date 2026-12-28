//! The front door for game sounds: a one-shot is a [`PlaySound`] event, a loop
//! is a [`SoundLoop`] component. The caller names the sound, its
//! [`SoundCategoryType`] and where it happens, and nothing else: the category
//! decides the level, the reach, the repeat interval and the voice count.
//!
//! ```rust
//! # use bevy::prelude::*;
//! # use nova_sound::prelude::*;
//! # fn demo(mut commands: Commands, door: Handle<AudioSource>, ship_section: Entity) {
//! commands.trigger(PlaySound {
//!     sound: door,
//!     category: SoundCategoryType::Machinery,
//!     at: SoundAt::Entity(ship_section),
//! });
//! # }
//! ```

use std::{collections::HashMap, time::Duration};

use bevy::{
    audio::{AudioSinkPlayback, SpatialAudioSink},
    prelude::*,
};

use super::{
    category::{SoundBus, SoundCategoryType},
    mixing::{area_cell, CueThrottle},
    voice::{AwaitingSink, CapIncumbent, LoopRelease, VoiceMarker, VoiceStartAt},
};

/// Marks the voice entity behind one [`PlaySound`] one-shot.
///
/// Exists for owners OUTSIDE this crate: the entity's own despawn rides its
/// audio sink (`PlaybackMode::Despawn`), which plays on the wall clock and is
/// never created without an output device, so nothing else can recognize a clip
/// that outlived whoever asked for it. nova_scenario scopes on this marker so a
/// one-shot spawned by a live scenario dies with the teardown instead of
/// playing into the next scenario.
#[derive(Component, Debug, Clone, Reflect)]
pub struct SfxAudioMarker;

/// Where a one-shot happens.
#[derive(Clone, Copy, PartialEq, Debug, Reflect)]
pub enum SoundAt {
    /// Interface feedback, heard flat. Only a [`SoundBus::Ui`] category may
    /// use it.
    Ui,
    /// On this entity, at its world position when the sound starts. The
    /// sound groups with the entity's `ChildOf` root, so one ship's bay doors
    /// share one voice. Only a [`SoundBus::Effect`] category may use it.
    Entity(Entity),
    /// On a body that is destroyed on this flush, which may be gone when the
    /// sound starts. The caller reads both values while the body stands: its
    /// world position, and its [`sound_root`] for the group. Only a
    /// [`SoundBus::Effect`] category may use it.
    Destroyed {
        /// The world position of the body.
        pose: Vec3,
        /// The body's [`sound_root`].
        root: Entity,
    },
    /// At a world point, for a sound with no body over it. It groups with the
    /// other sounds in its world cell. Only a [`SoundBus::Effect`] category
    /// may use it.
    Point(Vec3),
}

/// Play a one-shot sound. Trigger it; the engine spawns the voice and retires
/// it when the clip ends.
///
/// A category whose bus does not match `at` (a [`SoundBus::Ui`] category in
/// the world, or an [`SoundBus::Effect`] category at [`SoundAt::Ui`]) is a
/// programming error: it is logged and dropped. So is a loop category, and a
/// [`SoundBus::Music`] one.
#[derive(Event, Clone, Debug)]
pub struct PlaySound {
    /// The sound to play.
    pub sound: Handle<AudioSource>,
    /// What kind of sound it is.
    pub category: SoundCategoryType,
    /// Where it happens.
    pub at: SoundAt,
}

impl PlaySound {
    /// Interface feedback: `sound` heard flat as a `category` cue. The
    /// category must be a [`SoundBus::Ui`] one.
    pub fn ui(sound: Handle<AudioSource>, category: SoundCategoryType) -> Self {
        Self {
            sound,
            category,
            at: SoundAt::Ui,
        }
    }
}

/// A looping sound on this entity: heard from its world position on
/// [`SoundBus::Effect`], flat on [`SoundBus::Ui`].
///
/// The owner writes [`Self::intensity`] and [`Self::rate`] each frame; the
/// category maps the intensity onto its loop dB range.
///
/// The release is the engine's. Write zero on the frame the source idles and
/// the voice ramps to silence inside
/// [`LOOP_RELEASE_SECONDS`](super::LOOP_RELEASE_SECONDS). Do not ease the
/// intensity toward zero: every value above zero plays at least the bottom of
/// the dB range, so an eased tail holds the loop there until the ease ends.
/// Remove the component, or despawn the entity, to cut the loop with no
/// release.
#[derive(Component, Clone, Debug)]
pub struct SoundLoop {
    /// The sound to loop.
    pub sound: Handle<AudioSource>,
    /// What kind of loop it is. Must be a loop category.
    pub category: SoundCategoryType,
    /// How hard the source is working, `0.0..=1.0`. Zero is an idle source:
    /// the voice releases to silence.
    pub intensity: f32,
    /// Playback rate, which also shifts pitch. `1.0` is normal.
    pub rate: f32,
}

impl SoundLoop {
    /// A silent loop at normal rate. Raise [`Self::intensity`] to bring it in.
    pub fn new(sound: Handle<AudioSource>, category: SoundCategoryType) -> Self {
        Self {
            sound,
            category,
            intensity: 0.0,
            rate: 1.0,
        }
    }
}

/// Where a [`SoundVoice`] is heard from.
#[derive(Clone, Copy, PartialEq, Debug, Reflect)]
pub enum VoicePlace {
    /// Flat interface feedback.
    Ui,
    /// A fixed world point.
    At(Vec3),
    /// A loop's owner, re-read every frame. Silent once the owner is gone.
    Follow(Entity),
}

/// What a voice is counted with for the repeat interval and the voice cap.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Reflect)]
pub enum VoiceGroup {
    /// Interface feedback: one group per sound.
    Ui,
    /// Everything on one `ChildOf` root entity: one ship, one rock.
    Root(Entity),
    /// A world cell, for a sound with no body.
    Cell(IVec3),
}

/// One category sound the engine is playing. Spawned by the engine from a
/// [`PlaySound`] or a [`SoundLoop`]; read it, never spawn it.
#[derive(Component, Clone, Debug)]
#[require(VoiceMarker)]
pub struct SoundVoice {
    /// The sound.
    pub sound: Handle<AudioSource>,
    /// Its category.
    pub category: SoundCategoryType,
    /// Where it is heard from.
    pub place: VoicePlace,
    /// What it is counted with.
    pub group: VoiceGroup,
    /// Whether it loops.
    pub looping: bool,
    /// A loop's intensity, copied from its [`SoundLoop`] each frame. `1.0`
    /// for a one-shot.
    pub intensity: f32,
    /// Playback rate. `1.0` for a one-shot.
    pub rate: f32,
    /// When it was spawned, in real time: the cap stops the oldest one-shot.
    pub(crate) started: Duration,
    /// A loop's release ramp. Unused by a one-shot.
    pub(crate) release: LoopRelease,
}

/// A one-shot voice as it stands: what a save keeps of it, and what
/// [`restore_one_shot`] plays on from.
#[derive(Clone, Debug, PartialEq)]
pub struct OneShotState {
    /// The sound.
    pub sound: Handle<AudioSource>,
    /// Its category.
    pub category: SoundCategoryType,
    /// Where it is heard from.
    pub place: VoicePlace,
    /// What it is counted with.
    pub group: VoiceGroup,
    /// Its intensity.
    pub intensity: f32,
    /// Its playback rate.
    pub rate: f32,
    /// The place in the clip: where its sink stands, or where it starts
    /// while it waits for one.
    pub position: Duration,
    /// Real time since it started, which ranks it under the voice cap.
    pub age: Duration,
}

/// Every one-shot voice that plays or waits for its sink, in no order.
pub fn one_shot_voices(world: &World) -> Vec<OneShotState> {
    // The sinks are read per voice, not as optional query terms: a run with
    // no audio device never builds one, and a query naming a component the
    // world never saw finds nothing at all.
    let Some(mut query) = world.try_query::<(Entity, &SoundVoice)>() else {
        return Vec::new();
    };
    let now = world
        .get_resource::<Time<Real>>()
        .map_or(Duration::ZERO, Time::elapsed);
    query
        .iter(world)
        .filter(|(_, voice)| !voice.looping)
        .map(|(entity, voice)| OneShotState {
            sound: voice.sound.clone(),
            category: voice.category,
            place: voice.place,
            group: voice.group,
            intensity: voice.intensity,
            rate: voice.rate,
            position: world
                .get::<AudioSink>(entity)
                .map(AudioSinkPlayback::position)
                .or_else(|| {
                    world
                        .get::<SpatialAudioSink>(entity)
                        .map(AudioSinkPlayback::position)
                })
                .unwrap_or_else(|| {
                    world
                        .get::<VoiceStartAt>(entity)
                        .map_or(Duration::ZERO, |start| start.0)
                }),
            age: now.saturating_sub(voice.started),
        })
        .collect()
}

/// The [`SoundLoop`] owners whose voice held a slot under the loop cap last
/// frame. A Load gives the same owners back their slot
/// ([`restore_loop_incumbents`]), so the boundary pair keeps its order.
pub fn loop_incumbents(world: &World) -> Vec<Entity> {
    let Some(mut query) = world.try_query::<(Entity, &LoopVoice)>() else {
        return Vec::new();
    };
    query
        .iter(world)
        .filter(|(_, &LoopVoice(voice))| world.get::<CapIncumbent>(voice).is_some())
        .map(|(owner, _)| owner)
        .collect()
}

/// Give exactly these loop `owners` their slot under the cap. An owner with
/// no voice yet takes the slot when its voice spawns.
pub fn restore_loop_incumbents(world: &mut World, owners: &[Entity]) {
    let held: Vec<Entity> = world
        .query_filtered::<Entity, With<CapIncumbent>>()
        .iter(world)
        .collect();
    for voice in held {
        world.entity_mut(voice).remove::<CapIncumbent>();
    }
    let waiting: Vec<Entity> = world
        .query_filtered::<Entity, With<ResumedCapIncumbent>>()
        .iter(world)
        .collect();
    for owner in waiting {
        world.entity_mut(owner).remove::<ResumedCapIncumbent>();
    }
    for &owner in owners {
        let voice = world
            .get::<LoopVoice>(owner)
            .map(|&LoopVoice(voice)| voice)
            .filter(|&voice| world.get::<SoundVoice>(voice).is_some());
        match voice {
            Some(voice) => world.entity_mut(voice).insert(CapIncumbent),
            None => world.entity_mut(owner).insert(ResumedCapIncumbent),
        };
    }
}

/// On a [`SoundLoop`] owner a Load gave a slot under the cap before its voice
/// spawned: the voice spawns holding it.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct ResumedCapIncumbent;

/// Play a saved one-shot on from its place in the clip, ranked by its age.
pub fn restore_one_shot(world: &mut World, state: OneShotState) {
    let now = world
        .get_resource::<Time<Real>>()
        .map_or(Duration::ZERO, Time::elapsed);
    world.spawn((
        Name::new("Sound"),
        SfxAudioMarker,
        SoundVoice {
            sound: state.sound,
            category: state.category,
            place: state.place,
            group: state.group,
            looping: false,
            intensity: state.intensity,
            rate: state.rate,
            started: now.saturating_sub(state.age),
            release: LoopRelease::default(),
        },
        AwaitingSink(now),
        VoiceStartAt(state.position),
    ));
}

/// The repeat-interval budget, keyed by sound and group.
///
/// Interface feedback counts real time, as the menus it sounds in run on
/// it. A world sound counts the play clock (`Time<Virtual>`): its interval
/// stands still while play is paused, so a save keeps it and a Load puts
/// it back by [`SoundRepeat::world_ages`] and [`SoundRepeat::restore_world`].
///
/// A world key holds its clip's handle. A save names the clip by its asset
/// path, and a clip with no voice left unloads and forgets its path while
/// its key still counts down: a save in that gap was refused.
#[derive(Resource, Default)]
pub struct SoundRepeat {
    ui: CueThrottle<(AssetId<AudioSource>, VoiceGroup)>,
    world: HashMap<(AssetId<AudioSource>, VoiceGroup), PlayStamp>,
    world_clips: HashMap<AssetId<AudioSource>, Handle<AudioSource>>,
}

/// When a world key last fired, in whole nanoseconds of the play clock.
///
/// Exact, and signed: a Load restarts the play clock, so a key that fired
/// before the save can stand before the loaded clock's zero. An `f32` stamp
/// rounded each age at the magnitude of its own clock, so the loaded world
/// measured an interval in other last bits than the saved one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PlayStamp(i128);

impl PlayStamp {
    fn at(now: Duration) -> Self {
        Self(i128::try_from(now.as_nanos()).expect("the play clock fits in i128 nanoseconds"))
    }

    fn before(now: Duration, age: Duration) -> Self {
        Self(Self::at(now).0 - Self::at(age).0)
    }

    /// The play time from this stamp to `now`.
    fn age(self, now: Duration) -> Duration {
        let nanos = u64::try_from(Self::at(now).0 - self.0)
            .expect("a repeat key fired at or before the play clock's now");
        Duration::from_nanos(nanos)
    }
}

impl SoundRepeat {
    /// Each world sound's clip, its group and the play time since it last
    /// fired, at play time `now`.
    pub fn world_ages(&self, now: Duration) -> Vec<(Handle<AudioSource>, VoiceGroup, Duration)> {
        self.world
            .iter()
            .map(|(&(sound, group), &last)| {
                let clip = self
                    .world_clips
                    .get(&sound)
                    .expect("every world repeat key holds its clip");
                (clip.clone(), group, last.age(now))
            })
            .collect()
    }

    /// Drop the world sounds' budget. A key's group names a body or cell of
    /// the world that played it, so it means nothing in the next one.
    pub fn forget_world(&mut self) {
        self.world.clear();
        self.world_clips.clear();
    }

    /// Replace the world sounds' budget: each key last fired `age` of play
    /// time before `now`.
    pub fn restore_world(
        &mut self,
        now: Duration,
        ages: impl IntoIterator<Item = (Handle<AudioSource>, VoiceGroup, Duration)>,
    ) {
        self.forget_world();
        for (sound, group, age) in ages {
            self.world
                .insert((sound.id(), group), PlayStamp::before(now, age));
            self.world_clips.insert(sound.id(), sound);
        }
    }

    /// If the world `key` has not fired within `interval` seconds of play
    /// time, stamp it `now` and return true; otherwise false.
    fn allow_world(
        &mut self,
        key: (AssetId<AudioSource>, VoiceGroup),
        now: Duration,
        interval: f32,
    ) -> bool {
        if self
            .world
            .get(&key)
            .is_some_and(|last| last.age(now) < Duration::from_secs_f32(interval))
        {
            return false;
        }
        self.world.insert(key, PlayStamp::at(now));
        true
    }
}

/// How long a repeat key is kept after it last fired. Longer than every
/// category's repeat interval.
const SOUND_REPEAT_PRUNE_WINDOW: Duration = Duration::from_secs(2);

/// A [`SoundLoop`] owner's engine voice, linked while the loop plays.
#[derive(Component, Clone, Copy, Debug)]
pub struct LoopVoice(Entity);

/// Why a [`PlaySound`] was dropped.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SoundRefusal {
    /// A [`SoundBus::Ui`] category placed in the world, or an
    /// [`SoundBus::Effect`] category at [`SoundAt::Ui`].
    BusMismatch,
    /// A loop category fired as a one-shot.
    LoopAsOneShot,
    /// A [`SoundBus::Music`] category fired as a cue. Only the
    /// [`MusicDeck`](super::MusicDeck) plays music.
    MusicAsCue,
    /// [`SoundAt::Entity`] named an entity with no world pose.
    NoPose,
}

/// Marks a container whose children are separate bodies: a world sector that
/// owns the ships and rocks standing in it. [`sound_root`] stops below it, so
/// two ships in one sector are two groups.
#[derive(Component, Clone, Copy, Debug, Default, Reflect)]
#[reflect(Component)]
pub struct SoundGroupBoundary;

/// The ROOT of `entity`: the top of its `ChildOf` chain, or the last entity
/// below a [`SoundGroupBoundary`].
pub fn sound_root(
    entity: Entity,
    q_parents: &Query<&ChildOf>,
    q_boundaries: &Query<(), With<SoundGroupBoundary>>,
) -> Entity {
    let mut current = entity;
    while let Ok(&ChildOf(parent)) = q_parents.get(current) {
        if q_boundaries.contains(parent) {
            break;
        }
        current = parent;
    }
    current
}

/// Resolve where a one-shot plays and what it groups with. Pure, so the
/// refusals are testable without an app.
///
/// `pose` and `root` describe [`SoundAt::Entity`]'s entity and are not read
/// for the other places.
pub fn place_one_shot(
    category: SoundCategoryType,
    at: SoundAt,
    pose: Option<Vec3>,
    root: Entity,
) -> Result<(VoicePlace, VoiceGroup), SoundRefusal> {
    if category.is_loop() {
        return Err(SoundRefusal::LoopAsOneShot);
    }
    match (category.bus(), at) {
        (SoundBus::Music, _) => Err(SoundRefusal::MusicAsCue),
        (SoundBus::Ui, SoundAt::Ui) => Ok((VoicePlace::Ui, VoiceGroup::Ui)),
        (SoundBus::Effect, SoundAt::Point(point)) => {
            Ok((VoicePlace::At(point), VoiceGroup::Cell(area_cell(point))))
        }
        (SoundBus::Effect, SoundAt::Entity(_)) => pose
            .map(|pose| (VoicePlace::At(pose), VoiceGroup::Root(root)))
            .ok_or(SoundRefusal::NoPose),
        (SoundBus::Effect, SoundAt::Destroyed { pose, root }) => {
            Ok((VoicePlace::At(pose), VoiceGroup::Root(root)))
        }
        (SoundBus::Ui, SoundAt::Entity(_) | SoundAt::Destroyed { .. } | SoundAt::Point(_))
        | (SoundBus::Effect, SoundAt::Ui) => Err(SoundRefusal::BusMismatch),
    }
}

/// Turn a [`PlaySound`] into a voice, inside the category's repeat interval
/// and voice count.
pub(crate) fn on_play_sound(
    event: On<PlaySound>,
    mut commands: Commands,
    time: Res<Time<Real>>,
    play: Res<Time<Virtual>>,
    mut repeat: ResMut<SoundRepeat>,
    q_pose: Query<&GlobalTransform>,
    q_parents: Query<&ChildOf>,
    q_boundaries: Query<(), With<SoundGroupBoundary>>,
    q_voices: Query<(Entity, &SoundVoice)>,
) {
    let PlaySound {
        ref sound,
        category,
        at,
    } = *event;
    let (pose, root) = match at {
        SoundAt::Entity(entity) => (
            q_pose.get(entity).ok().map(GlobalTransform::translation),
            sound_root(entity, &q_parents, &q_boundaries),
        ),
        SoundAt::Ui | SoundAt::Destroyed { .. } | SoundAt::Point(_) => (None, Entity::PLACEHOLDER),
    };
    let (place, group) = match place_one_shot(category, at, pose, root) {
        Ok(placed) => placed,
        Err(SoundRefusal::NoPose) => {
            debug!("nova audio: dropped {category:?} at {at:?}: the entity has no pose");
            return;
        }
        Err(refusal) => {
            error!("nova audio: dropped {category:?} at {at:?}: {refusal:?}");
            return;
        }
    };
    let spec = category.spec();
    let now = time.elapsed();
    let key = (sound.id(), group);
    let allowed = match group {
        VoiceGroup::Ui => repeat
            .ui
            .allow(key, now.as_secs_f32(), spec.repeat_interval),
        VoiceGroup::Root(_) | VoiceGroup::Cell(_) => {
            repeat.allow_world(key, play.elapsed(), spec.repeat_interval)
        }
    };
    if !allowed {
        return;
    }
    if group != VoiceGroup::Ui {
        repeat.world_clips.insert(sound.id(), sound.clone());
    }

    // The voice count: stop the oldest one-shots of this sound in this group
    // until the new one fits.
    let mut playing: Vec<(Duration, Entity)> = q_voices
        .iter()
        .filter(|(_, voice)| {
            !voice.looping && voice.group == group && voice.sound.id() == sound.id()
        })
        .map(|(entity, voice)| (voice.started, entity))
        .collect();
    let keep = usize::from(spec.max_voices).saturating_sub(1);
    if playing.len() > keep {
        playing.sort_unstable();
        for (_, entity) in &playing[..playing.len() - keep] {
            commands.entity(*entity).try_despawn();
        }
    }

    commands.spawn((
        Name::new("Sound"),
        SfxAudioMarker,
        SoundVoice {
            sound: sound.clone(),
            category,
            place,
            group,
            looping: false,
            intensity: 1.0,
            rate: 1.0,
            started: now,
            release: LoopRelease::default(),
        },
        AwaitingSink(now),
        VoiceStartAt(Duration::ZERO),
    ));
}

/// Give every [`SoundLoop`] owner its voice, keep the voice's intensity and
/// rate in step with the owner, and restart it when the owner changes sound.
///
/// A voice that is gone (stopped with the world voices at the end of play) is
/// spawned again, silent until its owner raises the intensity.
pub(crate) fn sync_sound_loops(
    mut commands: Commands,
    time: Res<Time<Real>>,
    q_parents: Query<&ChildOf>,
    q_boundaries: Query<(), With<SoundGroupBoundary>>,
    q_owners: Query<(
        Entity,
        &SoundLoop,
        Option<&LoopVoice>,
        Has<ResumedCapIncumbent>,
    )>,
    mut q_voices: Query<&mut SoundVoice>,
) {
    for (owner, sound_loop, link, incumbent) in &q_owners {
        if let Some(&LoopVoice(voice)) = link {
            if let Ok(mut voice) = q_voices.get_mut(voice) {
                if voice.sound == sound_loop.sound && voice.category == sound_loop.category {
                    voice.intensity = sound_loop.intensity;
                    voice.rate = sound_loop.rate;
                    continue;
                }
            }
            commands.entity(voice).try_despawn();
        }
        if !sound_loop.category.is_loop() {
            error!(
                "nova audio: {owner} loops {:?}, which is not a loop category",
                sound_loop.category
            );
            commands.entity(owner).remove::<SoundLoop>();
            continue;
        }
        let voice = commands
            .spawn((
                Name::new("Sound Loop"),
                SoundVoice {
                    sound: sound_loop.sound.clone(),
                    category: sound_loop.category,
                    place: VoicePlace::Follow(owner),
                    group: VoiceGroup::Root(sound_root(owner, &q_parents, &q_boundaries)),
                    looping: true,
                    intensity: sound_loop.intensity,
                    rate: sound_loop.rate,
                    started: time.elapsed(),
                    release: LoopRelease::default(),
                },
            ))
            .id();
        commands.entity(owner).insert(LoopVoice(voice));
        if incumbent {
            commands.entity(voice).insert(CapIncumbent);
            commands.entity(owner).remove::<ResumedCapIncumbent>();
        }
    }
}

/// Stop a loop's voice with its [`SoundLoop`].
pub(crate) fn on_remove_sound_loop(
    remove: On<Remove<SoundLoop>>,
    mut commands: Commands,
    q_links: Query<&LoopVoice>,
) {
    if let Ok(&LoopVoice(voice)) = q_links.get(remove.entity) {
        commands.entity(voice).try_despawn();
        commands.entity(remove.entity).try_remove::<LoopVoice>();
    }
}

/// Keep the repeat budget bounded.
pub(crate) fn prune_sound_repeat(
    time: Res<Time<Real>>,
    play: Res<Time<Virtual>>,
    mut repeat: ResMut<SoundRepeat>,
) {
    repeat
        .ui
        .prune(time.elapsed_secs(), SOUND_REPEAT_PRUNE_WINDOW.as_secs_f32());
    let now = play.elapsed();
    let SoundRepeat {
        world, world_clips, ..
    } = &mut *repeat;
    world.retain(|_, last| last.age(now) < SOUND_REPEAT_PRUNE_WINDOW);
    world_clips.retain(|clip, _| world.keys().any(|(sound, _)| sound == clip));
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOBODY: Entity = Entity::PLACEHOLDER;

    #[test]
    fn a_bus_mismatch_is_refused() {
        assert_eq!(
            place_one_shot(
                SoundCategoryType::Cockpit,
                SoundAt::Point(Vec3::ZERO),
                None,
                NOBODY
            ),
            Err(SoundRefusal::BusMismatch),
            "a cockpit tone is never placed in the world"
        );
        assert_eq!(
            place_one_shot(
                SoundCategoryType::Cockpit,
                SoundAt::Entity(NOBODY),
                Some(Vec3::ZERO),
                NOBODY
            ),
            Err(SoundRefusal::BusMismatch)
        );
        assert_eq!(
            place_one_shot(SoundCategoryType::Weapon, SoundAt::Ui, None, NOBODY),
            Err(SoundRefusal::BusMismatch),
            "a gun is never heard flat"
        );
        assert!(place_one_shot(SoundCategoryType::Cockpit, SoundAt::Ui, None, NOBODY).is_ok());
    }

    #[test]
    fn a_loop_category_is_refused_as_a_one_shot() {
        assert_eq!(
            place_one_shot(
                SoundCategoryType::Drive,
                SoundAt::Point(Vec3::ZERO),
                None,
                NOBODY
            ),
            Err(SoundRefusal::LoopAsOneShot)
        );
    }

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()));
        app.init_asset::<AudioSource>();
        app.init_resource::<SoundRepeat>();
        app.add_observer(on_play_sound);
        app
    }

    /// A loop that held its slot under the cap holds it after a Load: the
    /// owner names it, and a voice spawned after the restore takes it.
    #[test]
    fn a_restored_cap_slot_reaches_a_loop_voice_spawned_later() {
        let mut app = app();
        app.add_systems(Update, sync_sound_loops);
        let owner = app
            .world_mut()
            .spawn(SoundLoop::new(Handle::default(), SoundCategoryType::Drive))
            .id();
        let other = app
            .world_mut()
            .spawn(SoundLoop::new(Handle::default(), SoundCategoryType::Drive))
            .id();
        restore_loop_incumbents(app.world_mut(), &[owner]);
        assert!(loop_incumbents(app.world()).is_empty(), "no voice yet");

        app.update();
        assert_eq!(loop_incumbents(app.world()), vec![owner]);

        restore_loop_incumbents(app.world_mut(), &[other]);
        assert_eq!(
            loop_incumbents(app.world()),
            vec![other],
            "a restore gives exactly the saved owners the slot"
        );
    }

    fn voices_in(app: &mut App, group: VoiceGroup) -> usize {
        let mut voices = app.world_mut().query::<&SoundVoice>();
        voices
            .iter(app.world())
            .filter(|voice| voice.group == group)
            .count()
    }

    /// Two bays on one ship opening on one frame are one door, and a second
    /// ship's door in the same frame is still heard.
    #[test]
    fn the_repeat_interval_holds_per_sound_and_root() {
        let mut app = app();
        // Both ships stand in one world sector, which is not their root.
        let sector = app
            .world_mut()
            .spawn((GlobalTransform::IDENTITY, SoundGroupBoundary))
            .id();
        let ship = app
            .world_mut()
            .spawn((GlobalTransform::IDENTITY, ChildOf(sector)))
            .id();
        let bays: Vec<Entity> = (0..3)
            .map(|_| {
                app.world_mut()
                    .spawn((GlobalTransform::IDENTITY, ChildOf(ship)))
                    .id()
            })
            .collect();
        let other_ship = app
            .world_mut()
            .spawn((GlobalTransform::IDENTITY, ChildOf(sector)))
            .id();
        let door: Handle<AudioSource> = Handle::default();
        let open = |entity| PlaySound {
            sound: door.clone(),
            category: SoundCategoryType::Machinery,
            at: SoundAt::Entity(entity),
        };
        for &bay in &bays {
            app.world_mut().trigger(open(bay));
        }
        app.world_mut().trigger(open(other_ship));
        app.update();

        assert_eq!(voices_in(&mut app, VoiceGroup::Root(ship)), 1);
        assert_eq!(voices_in(&mut app, VoiceGroup::Root(other_ship)), 1);
    }

    /// Past the category's voice count the oldest one-shot of that sound on
    /// that root is stopped for the new one.
    #[test]
    fn the_voice_count_holds_per_sound_and_root() {
        let mut app = app();
        let ship = app.world_mut().spawn(GlobalTransform::IDENTITY).id();
        let gun: Handle<AudioSource> = Handle::default();
        let max = usize::from(SoundCategoryType::Weapon.spec().max_voices);
        for _ in 0..max + 3 {
            app.world_mut()
                .resource_mut::<Time<Virtual>>()
                .advance_by(Duration::from_secs(1));
            app.world_mut().trigger(PlaySound {
                sound: gun.clone(),
                category: SoundCategoryType::Weapon,
                at: SoundAt::Entity(ship),
            });
            app.world_mut().flush();
        }
        assert_eq!(voices_in(&mut app, VoiceGroup::Root(ship)), max);
    }

    /// A world sound's repeat interval stands still while play is paused, and
    /// a Load that puts its age back holds it as the world that never exited.
    #[test]
    fn a_world_repeat_interval_counts_the_play_clock() {
        let mut app = app();
        let ship = app.world_mut().spawn(GlobalTransform::IDENTITY).id();
        let door: Handle<AudioSource> = Handle::default();
        let open = || PlaySound {
            sound: door.clone(),
            category: SoundCategoryType::Machinery,
            at: SoundAt::Entity(ship),
        };
        app.world_mut().trigger(open());
        app.world_mut().flush();
        // Real time passes, as in the pause menu; the play clock does not.
        app.world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(Duration::from_secs(10));
        app.world_mut().trigger(open());
        app.world_mut().flush();
        assert_eq!(voices_in(&mut app, VoiceGroup::Root(ship)), 1);

        let ages = app
            .world()
            .resource::<SoundRepeat>()
            .world_ages(Duration::ZERO);
        assert_eq!(
            ages,
            vec![(door.clone(), VoiceGroup::Root(ship), Duration::ZERO)]
        );
        let mut loaded = SoundRepeat::default();
        loaded.restore_world(Duration::from_secs(100), ages);
        assert_eq!(
            loaded.world_ages(Duration::from_secs(100)),
            vec![(door.clone(), VoiceGroup::Root(ship), Duration::ZERO)]
        );
    }

    /// A world sound's clip stays loaded while its repeat key counts down,
    /// so a save in that gap still names the clip by its path. The prune
    /// lets the clip go with the key.
    #[test]
    fn a_world_repeat_key_holds_its_clip_until_the_prune() {
        let mut app = app();
        app.add_systems(Update, prune_sound_repeat);
        let ship = app.world_mut().spawn(GlobalTransform::IDENTITY).id();
        let clip = app
            .world_mut()
            .resource_mut::<Assets<AudioSource>>()
            .add(AudioSource {
                bytes: Vec::<u8>::new().into(),
            });
        let id = clip.id();
        app.world_mut().trigger(PlaySound {
            sound: clip,
            category: SoundCategoryType::Machinery,
            at: SoundAt::Entity(ship),
        });
        app.world_mut().flush();
        // The voice ends: only the repeat key is left to hold the clip.
        let voices: Vec<Entity> = app
            .world_mut()
            .query_filtered::<Entity, With<SoundVoice>>()
            .iter(app.world())
            .collect();
        assert_eq!(voices.len(), 1, "delivery guard: the sound played");
        for voice in voices {
            app.world_mut().despawn(voice);
        }
        app.update();
        app.update();
        assert!(
            app.world()
                .resource::<Assets<AudioSource>>()
                .get(id)
                .is_some(),
            "the repeat key holds the clip"
        );

        app.world_mut()
            .resource_mut::<Time<Virtual>>()
            .advance_by(SOUND_REPEAT_PRUNE_WINDOW + Duration::from_secs(1));
        app.update();
        app.update();
        assert!(
            app.world()
                .resource::<SoundRepeat>()
                .world_ages(Duration::ZERO)
                .is_empty(),
            "delivery guard: the key is pruned"
        );
        assert!(
            app.world()
                .resource::<Assets<AudioSource>>()
                .get(id)
                .is_none(),
            "the pruned key lets the clip unload"
        );
    }
}
