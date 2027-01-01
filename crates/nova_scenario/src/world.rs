//! [`NovaEventWorld`]: the bridge an authored handler acts through.
//!
//! Handlers run outside the ECS, so they cannot touch `World` directly. They
//! queue intent here - commands, story lines, objectives, HUD readouts,
//! variables - and a pair of sync systems drains it into and out of the real
//! world each frame.
//!
//! Touch this module when adding a new thing an authored action can do.

/// Glob-import surface: `use nova_scenario::world::prelude::*` re-exports the
/// public API of this module.
pub mod prelude {
    pub use super::{scenario_has_settled, NovaEventWorld};
}

use core::time::Duration;
use std::{collections::VecDeque, sync::Arc};

// Bevy's platform Instant, not std's - `std::time::Instant::now` panics
// on wasm32-unknown-unknown, which this crate ships to.
use bevy::{
    ecs::world::CommandQueue,
    platform::collections::{HashMap, HashSet},
    platform::time::Instant,
    prelude::*,
};
use bevy_rand::prelude::WyRand;
use nova_events::prelude::{
    CommandsGameEventExt, EventWorld, OnOutcomeEvent, OnOutcomeEventInfo, SectorCoord,
};
use nova_gameplay::prelude::*;
use nova_hud::prelude::*;
use nova_input::prelude::message_goal;
use nova_ship::prelude::suspend_player_control;
use rand::RngExt as _;

use crate::{loader::WakeProfile, prelude::*};

/// How long ONE frame may spend applying queued scenario commands.
///
/// A shipped chapter's `OnStart` queues every object it spawns, and applying
/// that whole queue in one go cost a ~300 ms frame - a frame nothing can be
/// drawn on, so the loading panel froze on the exact frames it exists to cover.
/// The drain is chunked under this wall-clock budget instead: a slower machine
/// takes MORE FRAMES, and a frame never gives the drain more than a fifth of
/// itself.
///
/// A time budget rather than a command count because the commands are wildly
/// uneven - one clad ship is worth hundreds of rocks. One command is ALWAYS
/// applied per run, so an object costing more than the whole budget still lands
/// (overrunning by its own cost) instead of deadlocking the drain.
///
/// 3 ms is about a fifth of a 60 Hz frame, which leaves the rest of the
/// schedule its budget while still emptying a chapter's queue in a handful of
/// frames. That fifth is the rule, and this is its floor: a frame that is
/// already slow gets the same share of ITSELF (see [`SPAWN_DRAIN_FRAME_SHARE`]),
/// or a machine drawing a frame a second would land one rock per second and
/// keep a chapter's ships waiting a wall-clock minute behind its scatter.
const SPAWN_DRAIN_BUDGET: Duration = Duration::from_millis(3);

/// The fraction of the previous frame's wall time the drain may take when
/// that is more than [`SPAWN_DRAIN_BUDGET`].
const SPAWN_DRAIN_FRAME_SHARE: u32 = 5;

/// The story the live scenario belongs to: its campaign, or its own name.
fn intro_scene_name(world: &World) -> Option<String> {
    let scenario = world.get_resource::<CurrentScenario>()?.0.as_ref()?;
    let campaign = world
        .get_resource::<GameCampaigns>()
        .and_then(|campaigns| campaigns.of_scenario(&scenario.id));
    Some(
        campaign
            .map_or(&scenario.name, |campaign| &campaign.name)
            .clone(),
    )
}

/// Run condition: the live scenario has finished spawning AND its art is in
/// memory.
///
/// The scenario SCRIPT is gated on this - the clock, the `OnUpdate` pulse, the
/// keyed timers and the event dispatch all stand down while queued spawns are
/// still landing. An `OnUpdate` predicate that counts objects therefore never
/// reads a half-built world: the world is not yet LIVE, rather than briefly
/// inconsistent.
///
/// [`ScenarioPreload`] extends that to the scenario's glTF, so no mission time
/// passes behind a loading panel that is still up. Optional, because a rig can
/// register the clock without the loader plugin that owns the resource; a rig
/// with no warm-up settles on the spawn queue alone.
pub fn scenario_has_settled(
    world: Res<NovaEventWorld>,
    preload: Option<Res<ScenarioPreload>>,
) -> bool {
    !world.is_settling() && !preload.is_some_and(|preload| preload.is_pending())
}

/// One running [`SequenceActionConfig`]: the engine's cursor into an authored
/// step list.
///
/// The cursor CANNOT live in the action - `EventAction::action` takes `&self`,
/// actions are `Arc`-shared, and the handler index stores clones - so it lives
/// here under the authored literal key, exactly as a timer deadline does.
struct SequenceRun {
    /// The authored literal the sequence and its gates are filed under.
    key: String,
    /// The authored steps. Shared rather than owned so restarting or cloning
    /// the config does not copy the whole beat chain.
    steps: Arc<Vec<SequenceStepConfig>>,
    /// The step waiting to run. `steps.len()` once the run is finished.
    step: usize,
    /// Scenario clock when `step` became current - what `after` and `deadline`
    /// are both measured from.
    since: f64,
    /// The last line this run said before its current wait.
    last_story_line: Option<usize>,
    /// Whether this step's `until` gate has fired since the step became
    /// current. Cleared on every advance, so an early gate does not carry.
    gate_open: bool,
    /// Set when a deadline expired. A stopped run never advances again and
    /// keeps its key, so the failure cannot be papered over by a restart.
    stopped: bool,
    /// Set when this run is a SCENE rather than scenario logic: how it may be
    /// left, and whether it has reported its ending yet. `None` for a plain
    /// `Sequence`.
    cinematic: Option<CinematicRun>,
}

/// The part of a running [`SequenceRun`] that makes it a cinematic.
struct CinematicRun {
    /// Whether the outcome was already on screen when the scene started. The
    /// game freezes when this scene ends.
    of_outcome: bool,
    /// Whether the skip binding may end this scene: authored skippable, and
    /// safe to skip (see [`NovaEventWorld::may_be_skipped`]).
    skippable: bool,
    /// How many story messages there were when the scene started: its own
    /// lines are among those from here on.
    first_line: usize,
    /// Scenario clock when the scene started, for the skip hold-off.
    armed_at: f64,
    /// Whether the ending has been reported. A scene reports exactly one, so
    /// a cancel that races the last beat cannot fire the events twice.
    ended: bool,
}

/// What a keyed sequence restart would meet. See
/// [`NovaEventWorld::sequence_key_state`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SequenceKeyState {
    /// No run holds the key.
    Free,
    /// A live run holds it and is still advancing.
    Running,
    /// A run whose step blew its deadline holds it, and keeps it for the rest
    /// of the scenario.
    Stopped,
}

/// The outcome a scenario ended in.
struct DeclaredOutcome {
    config: OutcomeActionConfig,
    /// Whether the next `NextScenario` is still this outcome's: it has none
    /// yet, and no later outcome was refused.
    takes_next: bool,
    stage: OutcomeStageType,
}

/// How far a declared outcome is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OutcomeStageType {
    /// Not on screen yet.
    Waiting,
    /// On screen, with its `OnOutcome` event on the way to the handlers.
    Asked,
    /// The handlers ran. The world plays on while a scene of theirs does.
    Answered,
    /// The game stands still.
    Frozen,
}

/// Put a declared outcome on screen when its time has come, ask the scenario's
/// `OnOutcome` handlers, and keep [`OutcomePlaysOn`] up to date.
fn show_the_outcome(world: &mut World, talking: bool) {
    let shown = world
        .resource_mut::<NovaEventWorld>()
        .take_outcome_to_show(talking);
    let plays_on = world.resource_mut::<NovaEventWorld>().outcome_plays_on();
    if let Some(mut state) = world.get_resource_mut::<OutcomePlaysOn>() {
        state.set_if_neq(OutcomePlaysOn(plays_on));
    }
    let Some(config) = shown else {
        return;
    };
    let victory = config.outcome == ScenarioOutcomeKind::Victory;
    // Headless rigs run scenario scripts without the loader plugin.
    let Some(mut current) = world.get_resource_mut::<CurrentOutcome>() else {
        warn!("Outcome: no CurrentOutcome resource (scenario loader not loaded)");
        return;
    };
    current.0 = Some(config);
    // An opening card answers "where am I", which the outcome screen now does.
    world.resource_mut::<NovaEventWorld>().cinematic_title = None;
    if !victory {
        // The talk is about a task that is over, and its box would cover the
        // wreck. The log keeps the lines.
        let said: Vec<usize> =
            (0..world.resource::<NovaEventWorld>().story_messages.len()).collect();
        if let Some(mut queue) = world.get_resource_mut::<CommsQueue>() {
            queue.let_go(&said);
        }
    }
    if plays_on {
        // The screen has buttons for the pointer, so the helm must not answer.
        suspend_player_control(world);
        world
            .commands()
            .fire::<OnOutcomeEvent>(OnOutcomeEventInfo { victory });
    }
}

/// A cinematic that ended this frame, waiting for the driver to announce it.
pub(crate) struct CinematicEnding {
    /// The scene's authored key.
    pub key: String,
    /// Whether the player asked to leave. A skip announces itself BEFORE the
    /// finish, so the catch-up handler runs before the restore.
    pub skipped: bool,
}

impl SequenceRun {
    /// The delay before a dialogue beat that can run ahead of its clock.
    fn dialogue_delay(&self, story_index: usize, now: f64) -> Option<f64> {
        if self.last_story_line != Some(story_index)
            || self.stopped
            || self.cinematic.as_ref().is_some_and(|scene| scene.ended)
        {
            return None;
        }

        let next = self.steps.get(self.step)?;
        let after = next.after?;
        if next.until.is_some() || next.deadline.is_some() || now - self.since >= after {
            return None;
        }
        let after_group = self.step
            + 1
            + self.steps[self.step + 1..]
                .iter()
                .take_while(|step| step.runs_with_the_step_before())
                .count();
        // A scene ending can return the controls or start the next task.
        if self.cinematic.is_some() && after_group == self.steps.len() {
            return None;
        }
        let mut has_line = false;
        for action in self.steps[self.step..after_group]
            .iter()
            .flat_map(|step| &step.actions)
        {
            match action {
                EventActionConfig::NarrativeCue(cue) if cue.objective.is_none() => has_line = true,
                action if is_camera_cut(action) => (),
                _ => return None,
            }
        }
        has_line.then_some(after)
    }

    /// Whether the skip binding may end this run right now.
    fn is_skippable_at(&self, now: f64) -> bool {
        !self.stopped
            && self.step < self.steps.len()
            && self.cinematic.as_ref().is_some_and(|scene| {
                scene.skippable
                    && !scene.ended
                    && now - scene.armed_at >= CINEMATIC_SKIP_ARM_SECONDS
            })
    }

    /// Whether this run is a scene the player is sitting through right now.
    fn is_playing_cinematic(&self) -> bool {
        !self.stopped
            && self.step < self.steps.len()
            && self.cinematic.as_ref().is_some_and(|scene| !scene.ended)
    }

    /// Claim this run's one ending, or `None` if it is not a scene or has
    /// already reported.
    fn end_cinematic(&mut self, skipped: bool) -> Option<CinematicEnding> {
        let scene = self.cinematic.as_mut()?;
        if scene.ended {
            return None;
        }
        scene.ended = true;
        Some(CinematicEnding {
            key: self.key.clone(),
            skipped,
        })
    }

    /// The places in `story` of the lines that the played steps of this scene
    /// said. Other handlers can talk while a scene plays, and a skip must not
    /// take their lines.
    fn lines_said(&self, story: &[StoryMessage]) -> Vec<usize> {
        let Some(scene) = &self.cinematic else {
            return Vec::new();
        };
        let cues: Vec<&NarrativeCueActionConfig> = self.steps[..self.step]
            .iter()
            .flat_map(|step| &step.actions)
            .flat_map(EventActionConfig::outcomes)
            .filter_map(|action| match action {
                EventActionConfig::NarrativeCue(cue) => Some(cue),
                _ => None,
            })
            .collect();
        story
            .iter()
            .enumerate()
            .skip(scene.first_line)
            .filter(|(_, line)| {
                cues.iter()
                    .any(|cue| cue.speaker == line.speaker && cue.text == line.text)
            })
            .map(|(index, _)| index)
            .collect()
    }

    /// Whether a played step of this run posted `card`.
    fn posted_card(&self, card: &CinematicTitleActionConfig) -> bool {
        self.steps[..self.step]
            .iter()
            .flat_map(|step| &step.actions)
            .flat_map(EventActionConfig::outcomes)
            .any(|action| matches!(action, EventActionConfig::CinematicTitle(posted) if posted == card))
    }

    /// Whether a played step of this run showed `effect`.
    fn showed_effect(&self, effect: &ScreenEffectActionConfig) -> bool {
        self.steps[..self.step]
            .iter()
            .flat_map(|step| &step.actions)
            .flat_map(EventActionConfig::outcomes)
            .any(|action| matches!(action, EventActionConfig::ScreenEffect(shown) if shown == effect))
    }
}

/// A cut can accompany dialogue without changing how long a shot moves.
fn is_camera_cut(action: &EventActionConfig) -> bool {
    match action {
        EventActionConfig::SetCamera(pose) => pose.blend.is_none(),
        EventActionConfig::SetCameraAnchor(pose) => pose.blend.is_none(),
        _ => false,
    }
}

/// How many of `story` were said before the scenario second `since`. A save
/// does not keep a scene's first line, and this finds it again.
fn first_line_since(story: &[StoryMessage], since: f64) -> usize {
    story
        .iter()
        .position(|message| message.said_at.is_some_and(|at| at >= since))
        .unwrap_or(story.len())
}

/// What a stuck step was waiting for, for the deadline log line.
fn describe_step_gate(step: &SequenceStepConfig) -> String {
    match (&step.until, step.after) {
        (Some(gate), _) => format!("event {:?}", gate.name),
        (None, Some(after)) => format!("its {after}s delay"),
        (None, None) => "nothing".to_string(),
    }
}

/// The event world for the live scenario: the game-specific [`EventWorld`]
/// carrying scenario state that scenario actions read and write - objectives,
/// story log, mutable and watched variables, typed query snapshots, a deferred
/// command queue, and a queued next-scenario switch. Inserted as a resource by
/// the scenario stack and cleared at teardown; its `state_to_world_system`
/// mirrors this state into the bevy world (HUD, scenario switches) each frame.
#[derive(Resource, Default)]
pub struct NovaEventWorld {
    queued_commands: VecDeque<Box<dyn FnOnce(&mut Commands) + Send + Sync>>,
    objectives: Vec<ObjectiveActionConfig>,
    /// The completed objectives, in completion order. An id that is open again
    /// leaves it: a scenario counts by completing an objective and posting it
    /// again with its new text.
    completed_objectives: Vec<ObjectiveActionConfig>,
    /// The scenario's story-message log, in delivery order. Append-only within
    /// a scenario; cleared at teardown with the rest of the event world.
    story_messages: Vec<StoryMessage>,
    /// The scenario's active HUD readouts, in authored order. Upserted/cleared
    /// by slot via the `HudReadout` action; the sync copies each one's CURRENT
    /// bound-variable value into the HUD's [`HudReadouts`] resource every
    /// frame. Cleared at teardown with the rest of the event world.
    hud_readouts: Vec<HudReadoutActionConfig>,
    variables: HashMap<String, VariableLiteral>,
    watched_values: HashMap<String, VariableLiteral>,
    watches: Vec<WatchConfig>,
    /// Every entity query the loaded scenario can read: the list the
    /// per-frame sampler answers, and whether it is worth running at all. Set
    /// from `ScenarioConfig::entity_queries` at load; empty at teardown.
    entity_queries: Vec<EntityQuery>,
    /// The sector [`Self::sample_sector`] last published. `None` until the
    /// generated world reports one, and again at teardown.
    sector: Option<SectorCoord>,
    query_values: HashMap<QueryConfig, VariableLiteral>,
    scenario_elapsed: f64,
    /// Keyed timer deadlines on the pause-frozen scenario clock.
    timers: HashMap<String, f64>,
    /// Every `Sequence` the scenario has started, in start order. A `Vec`
    /// rather than a map because the driver walks them, and a walk over a hash
    /// map is not deterministic - two sequences whose beats land on one frame
    /// must land in the same order on every run.
    sequences: Vec<SequenceRun>,
    /// Cinematic endings the driver has not announced yet. Held rather than
    /// fired on the spot because the world has no `Commands`, and because a
    /// scene can end from three places (the last beat, the skip binding, a
    /// cancel action) that must all announce it the same way.
    cinematic_endings: Vec<CinematicEnding>,
    /// The scenes an `OnCinematicSkipped` handler answers for. From
    /// `ScenarioConfig::scenes_with_a_skip_handler` at load.
    scenes_with_a_skip_handler: HashSet<String>,
    /// How long the story log was when an `EndTalk` ran, for the sync to drop
    /// what still waits of it.
    talk_ended_at: Option<usize>,
    /// The story messages of a scene the player skipped, for the sync to take
    /// off the dialogue box.
    skipped_lines: Vec<usize>,
    /// The title card on screen, and the scenario time it was posted. One at a
    /// time: a second card replaces the first rather than stacking, because two
    /// cards are two answers to "where am I". Dropped when its hold runs out,
    /// or with a skip of the scene that posted it, so no handler has to take it
    /// down.
    cinematic_title: Option<(CinematicTitleActionConfig, f64)>,
    /// The screen effect that plays, and the scenario time it started. One at a
    /// time, and dropped when its time runs out or its scene is left early.
    screen_effect: Option<(ScreenEffectActionConfig, f64)>,
    /// How many pulses of the screen effect have called their sound.
    screen_effect_calls: u32,
    /// The sound the screen effect called last, which can still ring.
    screen_effect_ringing: Option<AssetRef<AudioSource>>,
    /// Every body a `ScatterObjects` action has placed this scenario, in
    /// placement order. Separation is a property of the FIELD, not of one
    /// action: a belt is authored as sibling scatters whose regions abut, and a
    /// per-action set would let two of them put rocks inside each other - the
    /// exact overlap separation exists to prevent. Cleared at teardown with the
    /// rest of the event world.
    scatter_placements: Vec<ScatterPlacement>,
    /// The queued scenario switch, if a `NextScenario` action has requested one.
    pub next_scenario: Option<NextScenarioActionConfig>,
    /// The delayed non-lingering cut's clock: armed by the NextScenario action,
    /// ticked by `state_to_world_system` on the world's (pause-frozen) time;
    /// the switch executes at expiry.
    pub next_scenario_delay: Option<Timer>,
    /// The stream `PickOne` draws from. The loader forks it from the seeded
    /// `GlobalRng` for a scenario that holds a `PickOne`; `None` in any other,
    /// so that scenario's gameplay stream does not move.
    pick_rng: Option<WyRand>,
    /// The outcome of the scenario, once an `Outcome` action declared one.
    outcome: Option<DeclaredOutcome>,
    /// Whether the scenario has an `OnOutcome` handler. From the scenario at
    /// load.
    answers_outcome: bool,
    /// Set by `BackdropDone`: the menu backdrop's act is finished and the menu
    /// may cut to its next backdrop. Cleared at teardown, so a cut that loads
    /// the successor also retires the request that asked for it.
    backdrop_done: bool,
    /// What the loaded scenario needs to be woken FOR, derived from its
    /// `OnUpdate` filters at load. See `loader::wake`.
    wake: WakeProfile,
    /// Variable names written since the last [`Self::take_wake`]. The pulse
    /// reads it to decide whether an `OnUpdate` event is worth queueing at all.
    dirty: HashSet<String>,
    /// The scenario clock at the last [`Self::take_wake`], so a scheduled wake
    /// time is tested as a CROSSING rather than a level - a level test would
    /// fire the pulse every frame after the threshold instead of once.
    wake_checked_at: f64,
    /// Logging-only: the last variable snapshot we debug-logged. `state_to_world_system`
    /// runs every frame, so it logs the variables only when they DIFFER from this, to
    /// avoid per-frame spam.
    last_logged_variables: HashMap<String, VariableLiteral>,
}

pub(crate) fn story_feed(story: &[StoryMessage]) -> StoryFeed {
    StoryFeed(
        story
            .iter()
            .map(|message| StoryLine {
                objective: message.objective.clone(),
                speaker: message.speaker.clone(),
                text: message.text.clone(),
                hint: message.hint.clone(),
                dwell: message.dwell,
                icon: message.icon.clone(),
                said_at: message.said_at,
            })
            .collect(),
    )
}

/// Whether the HUD's list already reads as the scenario's.
fn same_objectives(shown: &[Objective], state: &[ObjectiveActionConfig]) -> bool {
    shown.len() == state.len()
        && shown
            .iter()
            .zip(state)
            .all(|(have, want)| have.id == want.id && have.message == want.message)
}

/// The scenario's objectives as the HUD's list holds them.
fn shown_objectives(state: &[ObjectiveActionConfig]) -> Vec<Objective> {
    state
        .iter()
        .map(|objective| Objective::new(&objective.id, &objective.message))
        .collect()
}

impl EventWorld for NovaEventWorld {
    fn world_to_state_system(_world: &mut World) {
        // Nothing to carry from the bevy world into the event world: scatter is
        // not a preset lever, and nothing else needs live world state. Kept as a
        // required `EventWorld` method so the plumbing exists for an action that
        // does.
    }

    fn state_to_world_system(world: &mut World) {
        // Copy the objectives to the bevy world, mapping nova's scenario-action
        // config to the nova_gameplay Objective the HUD renders.
        // Write-on-diff, not a blind clear+extend: this system now runs every
        // frame (the OnUpdate pulse keeps the event queue warm), and an
        // unconditional write would flag GameObjectives changed every frame -
        // making the objectives panel despawn and respawn its text lines per
        // frame for the whole session.
        let state = world.resource::<Self>();
        let (open, completed) = (&state.objectives, &state.completed_objectives);
        let shown = world.resource::<GameObjectives>();
        if !same_objectives(&shown.objectives, open)
            || !same_objectives(&shown.completed, completed)
        {
            let next = GameObjectives {
                objectives: shown_objectives(open),
                completed: shown_objectives(completed),
            };
            *world.resource_mut::<GameObjectives>() = next;
        }

        // Copy the story log to the HUD's StoryFeed (nova_gameplay), the same
        // write-on-diff discipline as the objectives above. Length compare is
        // sufficient: the log is append-only within a scenario and emptied at
        // teardown. Guarded on the resource existing so event-world rigs
        // without the HUD half (unit tests, headless tools) keep working.
        let story = world.resource::<Self>().story_messages.clone();
        if let Some(mut feed) = world.get_resource_mut::<StoryFeed>() {
            if feed.0.len() != story.len() {
                *feed = story_feed(&story);
            }
        }

        // After the log copy, as for the lines of a skipped scene below.
        let talk_ended_at = world.resource_mut::<Self>().talk_ended_at.take();
        if let Some(said) = talk_ended_at {
            if let Some(mut queue) = world.get_resource_mut::<CommsQueue>() {
                queue.drop_waiting(said);
            }
        }

        // After the log copy, so the box knows the lines it lets go. They stay
        // in the log.
        let skipped = std::mem::take(&mut world.resource_mut::<Self>().skipped_lines);
        if !skipped.is_empty() {
            if let Some(mut queue) = world.get_resource_mut::<CommsQueue>() {
                queue.let_go(&skipped);
            }
        }

        // After the log copy, so a line posted this frame counts as talk.
        let talking = world
            .get_resource::<CommsQueue>()
            .zip(world.get_resource::<StoryFeed>())
            .is_some_and(|(talk, feed)| talk.has_more_to_say(feed));
        world.resource_mut::<Self>().sample_talking(talking);

        show_the_outcome(world, talking);

        // Tell the HUD whether a scene is playing, and which action leaves it
        // if the player may. A scene under the outcome screen shows the last
        // seconds of the flight, and the instruments stay for the screen after
        // it, so it does not count. Write-on-diff for the same reason the
        // objectives are: this runs every frame.
        let state = world.resource::<Self>();
        let scene = CinematicPrompt {
            playing: state.playing_cinematic().is_some() && !state.outcome_is_up(),
            skip_action: state
                .skippable_cinematic()
                .map(|_| CINEMATIC_SKIP_ACTION.to_string()),
        };
        if let Some(mut prompt) = world.get_resource_mut::<CinematicPrompt>() {
            prompt.set_if_neq(scene);
        }

        // Hand the HUD the live title card, with its age on the scenario's own
        // pause-frozen clock: the card holds through a pause rather than
        // bleeding away behind the menu. Write-on-diff like the objectives, but
        // the age changes every frame, so in practice this writes while a card
        // is up and stops when it expires.
        let has_card = world.resource_mut::<Self>().cinematic_title().is_some();
        let scene = has_card.then(|| intro_scene_name(world)).flatten();
        let card = world
            .resource_mut::<Self>()
            .cinematic_title()
            .map(|(config, age)| TitleCard {
                corner: config.corner.into(),
                // A scenario named like its own title says it once.
                scene: scene
                    .filter(|scene| scene.to_uppercase() != config.location.to_uppercase())
                    .unwrap_or_default(),
                location: config.location.clone(),
                date: config.date.clone(),
                note: config.note.clone(),
                age,
                seconds: config.seconds,
            });
        if let Some(mut title) = world.get_resource_mut::<CinematicTitle>() {
            if title.card != card {
                title.card = card;
            }
        }

        // The live screen effect, with its age on the same clock.
        let glow = world
            .resource_mut::<Self>()
            .screen_effect()
            .map(|(config, age)| LiveGlow {
                shape: match config.effect {
                    ScreenEffectType::Alert => GlowShapeType::Edge,
                },
                color: config.color,
                intensity: config.intensity,
                pulses: config.pulses,
                age,
                seconds: config.seconds,
            });
        if let Some(mut screen) = world.get_resource_mut::<ScreenGlow>() {
            screen.set_if_neq(ScreenGlow { glow });
        }
        sound_the_screen_effect(world);

        // Copy the active HUD readouts into the HUD's HudReadouts resource
        // (nova_gameplay), each with its bound variable's CURRENT value read
        // off the event world THIS frame. Unlike the story log this is NOT
        // append-only: the value tracks a live variable (the scenario clock
        // ticks while the scenario is live), so the set is rebuilt each frame
        // the sync runs rather than write-on-diff. Under the outcome/ pause
        // freeze the clock stops advancing and the sync stops re-running, so
        // the last value latches and the row PERSISTS at the final time (this
        // is how "final time on Victory" holds). The render side updates its
        // rows' text in place, so the resource write costs no entity churn.
        // Guarded on the resource existing so event-world rigs without the HUD
        // half keep working. An empty set (teardown or all readouts cleared)
        // drops every row - the same leak pin as the comms feed.
        let readouts: Vec<(HudReadoutActionConfig, f64)> = {
            let this = world.resource::<Self>();
            this.hud_readouts
                .iter()
                .map(|readout| {
                    let value = match this.get_variable(&readout.variable) {
                        Some(VariableLiteral::Number(n)) => *n,
                        // An undefined or non-numeric variable reads as 0.0,
                        // the same fail-closed default as scenario_elapsed
                        // before its first tick - a readout shown before its
                        // variable exists prints a zero, not garbage.
                        _ => 0.0,
                    };
                    (readout.clone(), value)
                })
                .collect()
        };
        if let Some(mut hud_readouts) = world.get_resource_mut::<HudReadouts>() {
            let next: Vec<HudReadoutEntry> = readouts
                .into_iter()
                .map(|(readout, value)| HudReadoutEntry {
                    slot: readout.slot,
                    label: readout.label,
                    format: readout.format.into(),
                    value,
                })
                .collect();
            if hud_readouts.0 != next {
                hud_readouts.0 = next;
            }
        }

        // Log variables ONLY when they change since the last log - this system
        // runs every frame (the OnUpdate pulse keeps the event queue warm), so
        // an unconditional log spams the debug stream. Clone the snapshot only
        // on a change. The engine clock is EXCLUDED from the diff: it advances
        // every live frame by design, and letting it count as "changed" would
        // defeat this guard.
        let changed_snapshot = {
            let this = world.resource::<Self>();
            if this.variables != this.last_logged_variables {
                // ONE line naming what actually moved, because that is the
                // question a reader watching a scenario has. Dumping the whole
                // table said "something changed" in N lines and made the reader
                // diff them by eye; the full table stays one trace away.
                let mut changed: Vec<String> = this
                    .variables
                    .iter()
                    .filter(|(key, value)| this.last_logged_variables.get(*key) != Some(*value))
                    .map(|(key, value)| format!("{key}={value:?}"))
                    .collect();
                // Teardown CLEARS the table, so a diff that only looked at what
                // is present now would report "0 changed" on the one transition
                // that dropped everything.
                changed.extend(
                    this.last_logged_variables
                        .keys()
                        .filter(|key| !this.variables.contains_key(*key))
                        .map(|key| format!("{key}=<removed>")),
                );
                // HashMap order is arbitrary, so an unsorted line would reorder
                // between two otherwise identical runs and defeat a log diff.
                changed.sort();
                debug!(
                    "scenario variables: {} changed of {} live ({})",
                    changed.len(),
                    this.variables.len(),
                    changed.join(", ")
                );
                for (key, value) in &this.variables {
                    trace!("Variable: {} = {:?}", key, value);
                }
                Some(this.variables.clone())
            } else {
                None
            }
        };
        if let Some(snapshot) = changed_snapshot {
            world.resource_mut::<Self>().last_logged_variables = snapshot;
        }

        // If a next scenario is queued (and not lingering), switch to it. `linger` keeps
        // the request pending without switching, so a scenario can stay on screen after a
        // NextScenario action until something clears the flag.
        let request = world.resource::<Self>().next_scenario.clone();
        if let Some(request) = request.filter(|r| !r.linger) {
            // The delayed cut: while the delay runs, the world keeps playing -
            // tick on the world's virtual clock (a paused game holds the cut)
            // and only switch at expiry.
            let delta = world.resource::<Time>().delta();
            let still_waiting = {
                let mut event_world = world.resource_mut::<Self>();
                match event_world.next_scenario_delay.as_mut() {
                    Some(timer) => !timer.tick(delta).is_finished(),
                    None => false,
                }
            };
            // No early return while waiting - the command-queue flush below
            // must keep running through the delay window, or every queued
            // spawn/effect starves until the cut.
            if !still_waiting {
                // Consume the request up front so the switch fires exactly once, rather than
                // relying on the subsequent LoadScenario/UnloadScenario to clear the world.
                world.resource_mut::<Self>().next_scenario = None;
                world.resource_mut::<Self>().next_scenario_delay = None;

                match world
                    .resource::<GameScenarios>()
                    .get(&request.scenario_id)
                    .cloned()
                {
                    Some(config) => {
                        debug!(
                            "state_to_world: switching to next scenario '{}'",
                            request.scenario_id
                        );
                        // A switch stays inside the launch that started the
                        // live scenario: an editor Play range's Retry is one.
                        let launch = world
                            .get_resource::<LaunchAdmission>()
                            .copied()
                            .unwrap_or_default();
                        world.trigger(LoadScenario(config, launch.0));
                    }
                    None => {
                        error!(
                            "state_to_world: next scenario id '{}' not found in GameScenarios; unloading",
                            request.scenario_id
                        );
                        world.trigger(UnloadScenario);
                    }
                }
            }
        }

        // CHUNKED, not drained (see [`SPAWN_DRAIN_BUDGET`]). One command is
        // popped and applied at a time, which is what keeps each object
        // ATOMIC: a ship's sections all land inside one `apply`, so the
        // `Added<SectionLinkPoints>` batch the integrity graph and the derived
        // skin key off is still complete the first time they see it.
        let last_frame = world
            .get_resource::<Time<Real>>()
            .map(Time::delta)
            .unwrap_or_default();
        let budget = SPAWN_DRAIN_BUDGET.max(last_frame / SPAWN_DRAIN_FRAME_SHARE);
        let started = Instant::now();
        while let Some(command) = world
            .resource_mut::<NovaEventWorld>()
            .queued_commands
            .pop_front()
        {
            let mut queue = CommandQueue::default();
            let mut commands = Commands::new(&mut queue, world);
            command(&mut commands);
            queue.apply(world);

            if started.elapsed() >= budget {
                break;
            }
        }
    }

    fn is_settling(&self) -> bool {
        !self.queued_commands.is_empty()
    }
}

impl NovaEventWorld {
    /// Reset all scenario state (variables, timers, objectives, story log,
    /// queued commands, and any pending switch) at scenario teardown.
    pub fn clear(&mut self) {
        // Undrained commands die with the scenario. Legitimate on teardown, but
        // a spawn that never landed is worth a trace for the scenario author.
        if !self.queued_commands.is_empty() {
            debug!(
                "NovaEventWorld::clear: discarding {} undrained command(s) at teardown",
                self.queued_commands.len()
            );
        }
        self.queued_commands.clear();
        self.objectives.clear();
        self.completed_objectives.clear();
        self.story_messages.clear();
        self.talk_ended_at = None;
        self.hud_readouts.clear();
        self.variables.clear();
        self.watched_values.clear();
        self.watches.clear();
        self.wake = WakeProfile::EveryFrame;
        self.dirty.clear();
        self.wake_checked_at = 0.0;
        self.entity_queries.clear();
        self.sector = None;
        self.query_values.clear();
        self.scenario_elapsed = 0.0;
        self.timers.clear();
        self.sequences.clear();
        self.cinematic_endings.clear();
        self.scenes_with_a_skip_handler.clear();
        self.skipped_lines.clear();
        self.cinematic_title = None;
        self.screen_effect = None;
        // The teardown stops the voice with every other one.
        self.screen_effect_ringing = None;
        self.scatter_placements.clear();
        self.pick_rng = None;
        self.next_scenario = None;
        self.next_scenario_delay = None;
        self.outcome = None;
        self.answers_outcome = false;
        self.backdrop_done = false;
    }

    /// Give `PickOne` the stream it draws from.
    pub(crate) fn set_pick_rng(&mut self, rng: WyRand) {
        self.pick_rng = Some(rng);
    }

    /// The stream of `PickOne` where it stands now, for a save.
    pub(crate) fn saved_pick_rng(&self) -> Option<WyRand> {
        self.pick_rng.clone()
    }

    /// Draw an index below `choices`. `None`, with an error in the log, when
    /// there is nothing to pick or no stream to draw from.
    pub(crate) fn draw_pick(&mut self, choices: usize) -> Option<usize> {
        if choices == 0 {
            error!("PickOne: no choices to pick from");
            return None;
        }
        let Some(rng) = &mut self.pick_rng else {
            error!("PickOne: the scenario opened with no seeded stream; nothing runs");
            return None;
        };
        Some(rng.random_range(0..choices))
    }

    /// Whether the loaded backdrop has reported its act finished
    /// (`BackdropDone`). The menu reads this to cut to its next backdrop.
    pub fn backdrop_done(&self) -> bool {
        self.backdrop_done
    }

    /// Record a `BackdropDone`. A repeat is a no-op: one finished act asks
    /// for one cut.
    pub fn mark_backdrop_done(&mut self) {
        self.backdrop_done = true;
    }

    /// Every body scattered so far this scenario, across ALL `ScatterObjects`
    /// actions. A scatter rejects a candidate that crowds any of them, so
    /// sibling fields with overlapping regions still spawn clear of each other.
    pub fn scatter_placements(&self) -> &[ScatterPlacement] {
        &self.scatter_placements
    }

    /// Record a body a scatter placed, so later scatters keep clear of it.
    pub fn push_scatter_placement(&mut self, placement: ScatterPlacement) {
        self.scatter_placements.push(placement);
    }

    /// Defer a closure that needs real Bevy world access; it runs at frame end
    /// when `state_to_world_system` drains the queue, in push order.
    pub fn push_command<F>(&mut self, f: F)
    where
        F: FnOnce(&mut Commands) + Send + Sync + 'static,
    {
        self.queued_commands.push_back(Box::new(f));
    }

    /// Append a narrative cue for the comms panel (see
    /// `NarrativeCueActionConfig`), said now on the scenario clock.
    pub fn push_narrative_cue(&mut self, message: NarrativeCueActionConfig) {
        if let Some(id) = &message.objective {
            match message_goal(&message.text) {
                Some(words) => self.push_objective(ObjectiveActionConfig::new(id, words)),
                // A lint error, so only a file that was never checked gets here.
                None => warn!("the line that gives objective '{id}' has no {{goal}} words"),
            }
        }
        self.story_messages.push(StoryMessage {
            objective: message.objective,
            speaker: message.speaker,
            text: message.text,
            hint: message.hint.filter(|hint| !hint.trim().is_empty()),
            dwell: message.dwell,
            icon: message.icon,
            said_at: Some(self.scenario_elapsed),
        });
        // At once, not at the next sample: a handler later in this flush must
        // not read the silence from before the line.
        self.sample_talking(true);
    }

    /// Drop the lines that still wait to be said (see [`EndTalkActionConfig`]).
    pub fn end_talk(&mut self) {
        self.talk_ended_at = Some(self.story_messages.len());
    }

    /// Show, update, or clear a HUD readout by slot (see
    /// `HudReadoutActionConfig`). A `visible: true` config upserts the slot
    /// (keeping authored order for a fresh slot, replacing config in place for
    /// an existing one); a `visible: false` config removes it. The sync then
    /// mirrors the active set - with each readout's live variable value - into
    /// the HUD's `HudReadouts` resource.
    pub fn set_hud_readout(&mut self, config: HudReadoutActionConfig) {
        match self
            .hud_readouts
            .iter_mut()
            .find(|existing| existing.slot == config.slot)
        {
            Some(existing) if config.visible => *existing = config,
            Some(_) => self.hud_readouts.retain(|r| r.slot != config.slot),
            None if config.visible => self.hud_readouts.push(config),
            None => {
                debug!(
                    "set_hud_readout: clear of unknown slot '{}' ignored",
                    config.slot
                );
            }
        }
    }

    /// Add a HUD objective; warns if one with the same id is already active.
    pub fn push_objective(&mut self, objective: ObjectiveActionConfig) {
        if self.objectives.iter().any(|obj| obj.id == objective.id) {
            warn!(
                "push_objective: objective id '{}' is already active; the scenario is \
                 adding a duplicate",
                objective.id
            );
        }
        debug!("push_objective: added objective '{}'", objective.id);
        self.completed_objectives
            .retain(|done| done.id != objective.id);
        self.objectives.push(objective);
    }

    /// Remove (complete) the HUD objective with the given id; warns if none is
    /// active under that id.
    pub fn remove_objective(&mut self, id: &str) {
        let completed: Vec<_> = self
            .objectives
            .extract_if(.., |objective| objective.id == id)
            .collect();
        if completed.is_empty() {
            warn!(
                "remove_objective: no active objective with id '{}' to complete; check the \
                 scenario for a typo or a missing Objective action that should create it",
                id
            );
        } else {
            debug!("remove_objective: completed objective '{}'", id);
            self.completed_objectives.extend(completed);
        }
    }

    /// Release a lingering `NextScenario` request so the switch fires on the
    /// next state sync. Returns false when nothing is queued. The one
    /// mechanism behind both the scenario-advance input (Enter/DPadDown) and
    /// the outcome overlay's Continue/Retry button.
    pub fn release_lingering_next(&mut self) -> bool {
        match self.next_scenario.as_mut() {
            Some(request) => {
                request.linger = false;
                // A release also skips any pending delayed cut: Enter during a
                // delay window jumps the beat, and a cross-handler overlay's
                // Continue is never a dead button (the frozen delay clock would
                // otherwise hold the switch under the pause forever).
                self.next_scenario_delay = None;
                true
            }
            None => false,
        }
    }

    /// Start or restart a timer. Returns false when the computed deadline is
    /// not finite.
    pub(crate) fn start_timer(&mut self, key: String, seconds: f64) -> bool {
        if key.trim().is_empty() || !seconds.is_finite() || seconds <= 0.0 {
            return false;
        }
        let deadline = self.scenario_elapsed + seconds;
        if !deadline.is_finite() {
            return false;
        }
        self.timers.insert(key, deadline);
        true
    }

    /// Cancel a timer. A missing key is a no-op.
    pub(crate) fn cancel_timer(&mut self, key: &str) {
        self.timers.remove(key);
    }

    /// Remove and return keys whose deadline has passed, in deterministic key
    /// order. Removing before dispatch lets an end handler restart the key.
    pub(crate) fn drain_ended_timers(&mut self, now: f64) -> Vec<String> {
        let mut ended: Vec<String> = self
            .timers
            .iter()
            .filter(|(_, deadline)| now >= **deadline)
            .map(|(key, _)| key.clone())
            .collect();
        ended.sort_unstable();
        for key in &ended {
            self.timers.remove(key);
        }
        ended
    }

    /// True when a timer is currently running. Intended for diagnostics and
    /// tests; authored content observes completion through `OnTimerEnd`.
    pub fn timer_is_running(&self, key: &str) -> bool {
        self.timers.contains_key(key)
    }

    /// Start a keyed sequence at its first step.
    ///
    /// Restarting a LIVE key is refused: the cursor is the sequence's only
    /// state, so a restart would replay beats the player has already seen. A
    /// finished run is pruned, so the same key may be started again later.
    pub(crate) fn start_sequence(&mut self, key: String, steps: Arc<Vec<SequenceStepConfig>>) {
        self.start_run(key, steps, None);
    }

    /// Start a keyed cinematic: the same cursor, plus the ending it owes.
    pub(crate) fn start_cinematic(
        &mut self,
        key: String,
        steps: Arc<Vec<SequenceStepConfig>>,
        skippable: bool,
    ) {
        let of_outcome = self.outcome_is_up();
        let skippable = skippable && !of_outcome && self.may_be_skipped(&key, &steps);
        let first_line = self.story_messages.len();
        let armed_at = self.scenario_elapsed;
        self.start_run(
            key,
            steps,
            Some(CinematicRun {
                of_outcome,
                skippable,
                first_line,
                armed_at,
                ended: false,
            }),
        );
    }

    /// Tell the world whether the scenario has an `OnOutcome` handler.
    pub(crate) fn set_answers_outcome(&mut self, answers: bool) {
        self.answers_outcome = answers;
    }

    /// Declare how the scenario ended. The first outcome is final: a later one
    /// changes nothing, and neither does a `NextScenario` beside it.
    pub(crate) fn declare_outcome(&mut self, config: OutcomeActionConfig) {
        if let Some(first) = &mut self.outcome {
            first.takes_next = false;
            debug!(
                "Outcome: {:?} refused, the scenario already ended in {:?}",
                config.outcome, first.config.outcome
            );
            return;
        }
        debug!("Outcome: declaring {:?}", config.outcome);
        self.outcome = Some(DeclaredOutcome {
            config,
            takes_next: true,
            stage: OutcomeStageType::Waiting,
        });
    }

    /// Queue a switch to another scenario; `false` if the outcome already has
    /// its next scenario. Without this, a loss under a shown victory would turn
    /// Continue into its own retry.
    pub(crate) fn queue_next_scenario(&mut self, next: NextScenarioActionConfig) -> bool {
        if let Some(outcome) = &mut self.outcome {
            if !outcome.takes_next {
                debug!(
                    "NextScenario: '{}' refused, the outcome is final",
                    next.scenario_id
                );
                return false;
            }
            outcome.takes_next = false;
        }
        self.next_scenario = Some(next);
        true
    }

    /// Whether an outcome is declared and not on screen yet.
    pub(crate) fn outcome_waits(&self) -> bool {
        self.outcome
            .as_ref()
            .is_some_and(|outcome| outcome.stage == OutcomeStageType::Waiting)
    }

    /// Whether the outcome is on screen.
    fn outcome_is_up(&self) -> bool {
        self.outcome.is_some() && !self.outcome_waits()
    }

    /// The `OnOutcome` event ran its handlers.
    pub(crate) fn outcome_was_answered(&mut self) {
        if let Some(outcome) = &mut self.outcome {
            if outcome.stage == OutcomeStageType::Asked {
                outcome.stage = OutcomeStageType::Answered;
            }
        }
    }

    /// The declared outcome, if it may come on screen now, marked as shown. A
    /// win waits for the talk to end, so it cuts no last words off. A queued
    /// switch that does not linger replaces the outcome screen altogether.
    fn take_outcome_to_show(&mut self, talking: bool) -> Option<OutcomeActionConfig> {
        if self.next_scenario.as_ref().is_some_and(|next| !next.linger) {
            return None;
        }
        let answers = self.answers_outcome;
        let outcome = self.outcome.as_mut()?;
        let win = outcome.config.outcome == ScenarioOutcomeKind::Victory;
        if outcome.stage != OutcomeStageType::Waiting || (win && talking) {
            return None;
        }
        outcome.stage = if answers {
            OutcomeStageType::Asked
        } else {
            OutcomeStageType::Frozen
        };
        Some(outcome.config.clone())
    }

    /// Whether the world plays on under the shown outcome. Once it does not,
    /// it never does again.
    fn outcome_plays_on(&mut self) -> bool {
        let scene = self.sequences.iter().any(|run| {
            run.is_playing_cinematic() && run.cinematic.as_ref().is_some_and(|s| s.of_outcome)
        });
        let Some(outcome) = &mut self.outcome else {
            return false;
        };
        if outcome.stage == OutcomeStageType::Answered && !scene {
            outcome.stage = OutcomeStageType::Frozen;
        }
        matches!(
            outcome.stage,
            OutcomeStageType::Asked | OutcomeStageType::Answered
        )
    }

    /// Tell the world which scenes have an `OnCinematicSkipped` handler. Pass
    /// `ScenarioConfig::scenes_with_a_skip_handler`.
    pub(crate) fn set_scenes_with_a_skip_handler(&mut self, scenes: HashSet<String>) {
        self.scenes_with_a_skip_handler = scenes;
    }

    /// Whether a skip of this scene leaves the scenario whole: its beats hold
    /// only what a skip may drop, or a handler answers for the rest.
    fn may_be_skipped(&self, key: &str, steps: &[SequenceStepConfig]) -> bool {
        let lasting = steps
            .iter()
            .flat_map(|step| &step.actions)
            .flat_map(EventActionConfig::outcomes)
            .find(|action| !action.is_scene_dressing());
        match lasting {
            Some(action) if !self.scenes_with_a_skip_handler.contains(key) => {
                warn!(
                    "cinematic '{key}' runs {} and has no OnCinematicSkipped handler; \
                     the player cannot skip it",
                    action.tag().label()
                );
                false
            }
            _ => true,
        }
    }

    fn start_run(
        &mut self,
        key: String,
        steps: Arc<Vec<SequenceStepConfig>>,
        cinematic: Option<CinematicRun>,
    ) {
        self.prune_finished_sequences();
        match self.sequence_key_state(&key) {
            SequenceKeyState::Free => {}
            SequenceKeyState::Running => {
                error!("sequence '{key}' is already running; ignoring the restart");
                return;
            }
            SequenceKeyState::Stopped => {
                error!(
                    "sequence '{key}' stopped at a step deadline and keeps its key; \
                     ignoring the restart. Fix the step that could not finish."
                );
                return;
            }
        }
        if cinematic.is_some() {
            debug!("start_cinematic: '{key}'");
        }
        self.sequences.push(SequenceRun {
            key,
            steps,
            step: 0,
            since: self.scenario_elapsed,
            last_story_line: None,
            gate_open: false,
            stopped: false,
            cinematic,
        });
    }

    /// End the live skippable scene, as the player asked. `false` when no
    /// scene is asking to be left - a stray press, or one inside the hold-off.
    pub(crate) fn skip_cinematic(&mut self) -> bool {
        if self.outcome_is_up() {
            return false;
        }
        let now = self.scenario_elapsed;
        let Some(run) = self
            .sequences
            .iter_mut()
            .find(|run| run.is_skippable_at(now))
        else {
            return false;
        };
        let lines = run.lines_said(&self.story_messages);
        // What the scenario says next must not come up under the scene's card.
        if matches!(&self.cinematic_title, Some((card, _)) if run.posted_card(card)) {
            self.cinematic_title = None;
        }
        if matches!(&self.screen_effect, Some((effect, _)) if run.showed_effect(effect)) {
            self.screen_effect = None;
        }
        run.step = run.steps.len();
        let ending = run.end_cinematic(true);
        let skipped = ending.is_some();
        self.skipped_lines.extend(lines);
        self.cinematic_endings.extend(ending);
        skipped
    }

    /// Shorten only the dialogue delay associated with the dismissed line.
    /// The normal driver delivers its actions and starts the next step's wait.
    pub(crate) fn hurry_dialogue(&mut self, story_index: usize) {
        if self.outcome_is_up() || Some(story_index) != self.story_messages.len().checked_sub(1) {
            return;
        }
        let now = self.scenario_elapsed;
        let mut candidates = self.sequences.iter_mut().filter_map(|run| {
            let after = run.dialogue_delay(story_index, now)?;
            Some((run, after))
        });
        if let (Some((run, after)), None) = (candidates.next(), candidates.next()) {
            debug!(
                "hurry_dialogue: '{}' advanced past story line {story_index}",
                run.key
            );
            run.since = (now - after).next_down();
        }
    }

    /// End a named scene from the scenario. Announces a finish, never a skip.
    ///
    /// Cancelling a key no scene is playing is a QUIET no-op, which is what
    /// `/create/actions/` promises: the ordinary shape is a handler that gives
    /// the scene back whatever it took and cancels it in case it is still
    /// running, and on every path where it is not, an `error!` would be the
    /// engine shouting at correct content. A key no `Cinematic` action in the
    /// scenario plays is caught by lint, where an author can act on it.
    pub(crate) fn cancel_cinematic(&mut self, key: &str) {
        let Some(run) = self
            .sequences
            .iter_mut()
            .find(|run| run.key == key && run.cinematic.is_some())
        else {
            debug!("CancelCinematic: no cinematic '{key}' is running");
            return;
        };
        if matches!(&self.screen_effect, Some((effect, _)) if run.showed_effect(effect)) {
            self.screen_effect = None;
        }
        run.step = run.steps.len();
        let ending = run.end_cinematic(false);
        self.cinematic_endings.extend(ending);
    }

    /// Start a screen effect in place of the one that plays (see
    /// [`ScreenEffectActionConfig`]).
    pub fn post_screen_effect(&mut self, config: ScreenEffectActionConfig) {
        self.screen_effect = Some((config, self.scenario_elapsed));
        self.screen_effect_calls = 0;
    }

    /// End the screen effect that plays (see [`ClearScreenEffectActionConfig`]).
    pub(crate) fn clear_screen_effect(&mut self) {
        self.screen_effect = None;
    }

    /// What the sound of the screen effect does now: a call for a pulse that
    /// started since the last read, a cut when the effect that called is gone.
    pub(crate) fn take_screen_effect_sound(&mut self) -> ScreenEffectSound {
        let playing = self.screen_effect().and_then(|(config, age)| {
            let sound = config.sound.clone()?;
            Some((sound, config.pulses_started(age)))
        });
        let stop = self
            .screen_effect_ringing
            .take_if(|ringing| playing.as_ref().is_none_or(|(sound, _)| sound != ringing));
        let play = playing
            .filter(|(_, started)| *started > self.screen_effect_calls)
            .map(|(sound, started)| {
                self.screen_effect_calls = started;
                self.screen_effect_ringing = Some(sound.clone());
                sound
            });
        ScreenEffectSound { stop, play }
    }

    /// The screen effect that plays right now with its age. Reading expires it,
    /// as it does a title card. None plays with the outcome screen: the
    /// scenario clock stops behind that, and the effect would stand still.
    pub fn screen_effect(&mut self) -> Option<(&ScreenEffectActionConfig, f32)> {
        let now = self.scenario_elapsed;
        let over = self.outcome_is_up()
            || self
                .screen_effect
                .as_ref()
                .is_some_and(|(config, since)| now - since >= f64::from(config.seconds));
        if over {
            self.screen_effect = None;
        }
        #[expect(
            clippy::cast_possible_truncation,
            reason = "an age in seconds, for a fade"
        )]
        self.screen_effect
            .as_ref()
            .map(|(config, since)| (config, (now - since) as f32))
    }

    /// Show a title card, replacing whatever card is up (see
    /// [`CinematicTitleActionConfig`]).
    pub fn post_cinematic_title(&mut self, config: CinematicTitleActionConfig) {
        let now = self.scenario_elapsed;
        self.cinematic_title = Some((config, now));
    }

    /// The card on screen right now with its age, or `None` once its hold has
    /// run out. Reading is what expires it: the card is presentation, and a
    /// scenario that is not being synced has no screen to be on.
    pub fn cinematic_title(&mut self) -> Option<(&CinematicTitleActionConfig, f32)> {
        let now = self.scenario_elapsed;
        let (config, posted_at) = self.cinematic_title.as_ref()?;
        #[expect(
            clippy::cast_possible_truncation,
            reason = "an age in seconds, for a fade"
        )]
        let age = (now - posted_at) as f32;
        if age >= config.seconds {
            self.cinematic_title = None;
            return None;
        }
        self.cinematic_title
            .as_ref()
            .map(|(config, _)| (config, age))
    }

    /// Give an opening a quiet lead-in and hold automatic music while its
    /// first cinematic or title card is still on screen. The opening threshold
    /// is on the scenario clock, so time behind the loading screen is quiet too.
    pub(crate) fn opening_holds_music(&self) -> bool {
        const OPENING_LEAD_IN_SECONDS: f64 = 1.0;
        let now = self.scenario_elapsed;
        now < OPENING_LEAD_IN_SECONDS
            || self.sequences.iter().any(|run| {
                run.is_playing_cinematic()
                    && run
                        .cinematic
                        .as_ref()
                        .is_some_and(|scene| scene.armed_at < OPENING_LEAD_IN_SECONDS)
            })
            || self
                .cinematic_title
                .as_ref()
                .is_some_and(|(card, posted_at)| {
                    *posted_at < OPENING_LEAD_IN_SECONDS
                        && now - posted_at < f64::from(card.seconds)
                })
    }

    /// The key of the scene playing right now, skippable or not. The letterbox
    /// is up and the flight controls are the scene's, not the player's.
    pub fn playing_cinematic(&self) -> Option<&str> {
        self.sequences
            .iter()
            .find(|run| run.is_playing_cinematic())
            .map(|run| run.key.as_str())
    }

    /// The key of the scene the player may leave right now, for the HUD prompt.
    /// None under an outcome: the key is Continue or Retry there.
    pub fn skippable_cinematic(&self) -> Option<&str> {
        if self.outcome_is_up() {
            return None;
        }
        let now = self.scenario_elapsed;
        self.sequences
            .iter()
            .find(|run| run.is_skippable_at(now))
            .map(|run| run.key.as_str())
    }

    /// Take the endings the driver has yet to announce.
    pub(crate) fn drain_cinematic_endings(&mut self) -> Vec<CinematicEnding> {
        std::mem::take(&mut self.cinematic_endings)
    }

    /// Open the `until` gate of one step, from the handler the loader spawned
    /// for it.
    ///
    /// The step index is checked against the cursor, so a gate event that
    /// arrives while the cursor is somewhere else does nothing. That is the
    /// ordering guarantee: a step is armed by the run reaching it, never by the
    /// world happening to satisfy it early.
    pub(crate) fn open_sequence_gate(&mut self, key: &str, step: usize) {
        let Some(run) = self.sequences.iter_mut().find(|run| run.key == key) else {
            return;
        };
        if run.stopped || run.step != step {
            return;
        }
        run.gate_open = true;
    }

    /// Advance the first sequence whose current step is ready, and return that
    /// step's actions and whether it is the first step of a cinematic.
    ///
    /// The cursor moves BEFORE the actions are handed back, so a step that
    /// starts another sequence - or writes anything else back into this world -
    /// cannot see a cursor that is still standing on itself. The driver calls
    /// this in a loop, so a run of zero-delay steps resolves within one frame.
    pub(crate) fn take_ready_sequence_step(
        &mut self,
        now: f64,
    ) -> Option<(Vec<EventActionConfig>, bool)> {
        self.prune_finished_sequences();
        let mut endings = Vec::new();
        let mut ready = None;
        for run in &mut self.sequences {
            if run.stopped {
                continue;
            }
            let Some(step) = run.steps.get(run.step) else {
                continue;
            };
            let waited = now - run.since;
            let after_done = step.after.is_none_or(|after| waited >= after);
            let gate_done = step.until.is_none() || run.gate_open;
            if after_done && gate_done {
                // Only direct cues and cuts can keep a dialogue exchange
                // open. Count these cues before the driver appends them.
                let count = step
                    .actions
                    .iter()
                    .try_fold(0, |count, action| match action {
                        EventActionConfig::NarrativeCue(_) => Some(count + 1),
                        action if is_camera_cut(action) => Some(count),
                        _ => None,
                    });
                run.last_story_line = match count {
                    Some(0) => run.last_story_line,
                    Some(count) => Some(self.story_messages.len() + count - 1),
                    None => None,
                };
                let actions = step.actions.clone();
                let opening_cinematic = run.step == 0 && run.cinematic.is_some();
                run.step += 1;
                run.since = now;
                run.gate_open = false;
                if run.step >= run.steps.len() {
                    endings.extend(run.end_cinematic(false));
                }
                ready = Some((actions, opening_cinematic));
                break;
            }
            // A step that can never finish is a soft-lock, which is the worst
            // thing a scenario can ship. Stop the run and SAY SO rather than
            // skipping ahead, which would hide the authoring bug behind a
            // scenario that still limps to its end.
            if step.deadline.is_some_and(|deadline| waited >= deadline) {
                error!(
                    "sequence '{}' step {} passed its {}s deadline waiting for {}; the sequence stops here",
                    run.key,
                    run.step,
                    step.deadline.unwrap_or_default(),
                    describe_step_gate(step),
                );
                run.stopped = true;
                // A stuck scene is the author's bug, but the camera and the
                // controls it took are the PLAYER's. The ending still fires.
                endings.extend(run.end_cinematic(false));
            }
        }
        self.cinematic_endings.append(&mut endings);
        ready
    }

    /// Drop runs that reached the end of their step list, freeing the key. A
    /// run STOPPED by a deadline is kept: its key stays occupied so a restart
    /// cannot paper over the failure.
    fn prune_finished_sequences(&mut self) {
        self.sequences
            .retain(|run| run.stopped || run.step < run.steps.len());
    }

    /// What a restart of `key` would meet.
    ///
    /// Two occupied states, not one: a run the deadline STOPPED is finished as
    /// far as the world is concerned - it advances no further and a cinematic
    /// has already reported its ending - but it keeps its key on purpose, so an
    /// authoring bug cannot be papered over by restarting the scene. Calling
    /// that "already running" told the author to look for a live sequence that
    /// is not there.
    pub(crate) fn sequence_key_state(&self, key: &str) -> SequenceKeyState {
        match self.sequences.iter().find(|run| run.key == key) {
            None => SequenceKeyState::Free,
            Some(run) if run.stopped => SequenceKeyState::Stopped,
            Some(_) => SequenceKeyState::Running,
        }
    }

    /// Which step a sequence is standing on, or `None` when no run holds that
    /// key. Diagnostics and tests; authored content never reads the cursor.
    pub fn sequence_step(&self, key: &str) -> Option<usize> {
        self.sequences
            .iter()
            .find(|run| run.key == key)
            .map(|run| run.step)
    }

    /// Set a mutable scenario variable, unless a watch owns the name.
    pub fn insert_variable(&mut self, key: String, value: VariableLiteral) {
        if self.watches.iter().any(|watch| watch.variable == key) {
            error!("cannot write watched scenario variable '{}'", key);
            return;
        }
        self.dirty.insert(key.clone());
        self.variables.insert(key, value);
    }

    /// Read a mutable or watched scenario variable by key.
    pub fn get_variable(&self, key: &str) -> Option<&VariableLiteral> {
        self.watched_values
            .get(key)
            .or_else(|| self.variables.get(key))
    }

    /// Configure the watches owned by the newly loaded scenario.
    ///
    /// `entity_queries` covers the whole scenario, not just `watches`: an
    /// entity query is equally legal as an inline expression factor, and the
    /// sampler answers only the queries listed here. Pass
    /// `ScenarioConfig::entity_queries`.
    pub(crate) fn set_watches(
        &mut self,
        watches: Vec<WatchConfig>,
        entity_queries: Vec<EntityQuery>,
    ) {
        self.watches = watches;
        self.entity_queries = entity_queries;
        self.query_values.insert(
            QueryConfig::Scenario(ScenarioQuery {
                property: ScenarioProperty::Elapsed,
            }),
            VariableLiteral::Number(self.scenario_elapsed),
        );
        self.watched_values.clear();
        self.publish_watches();
    }

    /// Install the loaded scenario's wake profile. Set from `loader::wake`
    /// beside [`Self::set_watches`]; `EveryFrame` again at teardown.
    pub(crate) fn set_wake(&mut self, wake: WakeProfile) {
        self.wake = wake;
        self.dirty.clear();
        self.wake_checked_at = self.scenario_elapsed;
    }

    /// Whether the `OnUpdate` pulse is worth firing this frame.
    ///
    /// Two reasons to wake, and neither is a poll: a variable some `OnUpdate`
    /// filter reads was written, or the clock crossed a threshold one compares
    /// against. `EveryFrame` is the fail-safe answer for a scenario the
    /// analyser could not prove - the cost of a miss is today's behaviour.
    ///
    /// Read-only, because a Bevy run condition must be. The pulse itself calls
    /// [`Self::consume_wake`] when it fires, so a frame that does NOT fire
    /// leaves the reasons standing rather than swallowing them.
    pub(crate) fn is_wake_due(&self) -> bool {
        match &self.wake {
            WakeProfile::EveryFrame => true,
            WakeProfile::OnChange { vars, times } => {
                let crossed = times
                    .iter()
                    .any(|at| self.wake_checked_at < *at && *at <= self.scenario_elapsed);
                crossed || !self.dirty.is_disjoint(vars)
            }
        }
    }

    /// Retire the reasons the pulse just fired for. A scheduled time is tested
    /// as a CROSSING of this mark, so a threshold fires once and not on every
    /// frame after it.
    pub(crate) fn consume_wake(&mut self) {
        self.dirty.clear();
        self.wake_checked_at = self.scenario_elapsed;
    }

    /// Whether the loaded scenario can read an entity query - the gate on the
    /// per-frame entity sampler.
    pub(crate) fn reads_entity_queries(&self) -> bool {
        !self.entity_queries.is_empty()
    }

    /// Every entity query the loaded scenario can read.
    pub(crate) fn entity_queries(&self) -> &[EntityQuery] {
        &self.entity_queries
    }

    fn publish_watches(&mut self) {
        self.watched_values.clear();
        for watch in &self.watches {
            if let Some(value) = self.query_values.get(&watch.query) {
                self.watched_values
                    .insert(watch.variable.clone(), value.clone());
            }
        }
    }

    /// Current pause-frozen scenario time.
    pub fn scenario_elapsed(&self) -> f64 {
        self.scenario_elapsed
    }

    /// The objectives on the HUD, in posting order.
    pub fn objectives(&self) -> &[ObjectiveActionConfig] {
        &self.objectives
    }

    /// The completed objectives, in completion order.
    pub fn completed_objectives(&self) -> &[ObjectiveActionConfig] {
        &self.completed_objectives
    }

    /// The story log, in delivery order.
    pub fn story_messages(&self) -> &[StoryMessage] {
        &self.story_messages
    }

    /// The active HUD readouts, in authored order.
    pub fn hud_readouts(&self) -> &[HudReadoutActionConfig] {
        &self.hud_readouts
    }

    /// The mutable scenario variables alone (unordered): what a save keeps.
    /// Watched values are derived from the world and come back on their own.
    pub fn mutable_variables(&self) -> impl Iterator<Item = (&String, &VariableLiteral)> {
        self.variables.iter()
    }

    /// Every running keyed timer with the seconds it has left (unordered).
    pub fn timers_remaining(&self) -> impl Iterator<Item = (String, f64)> + '_ {
        self.timers
            .iter()
            .map(|(key, deadline)| (key.clone(), deadline - self.scenario_elapsed))
    }

    /// The seconds a running timer has left, or `None` when no timer runs
    /// under `key`.
    pub fn timer_remaining(&self, key: &str) -> Option<f64> {
        self.timers
            .get(key)
            .map(|deadline| deadline - self.scenario_elapsed)
    }

    /// Every run that holds its key, for a save: its step, the seconds it
    /// has stood there and the scene part of a cinematic.
    pub(crate) fn saved_sequences(&self) -> Vec<SavedSequence> {
        let now = self.scenario_elapsed;
        self.sequences
            .iter()
            .filter(|run| run.stopped || run.step < run.steps.len())
            .map(|run| SavedSequence {
                key: run.key.clone(),
                steps: run.steps.as_ref().clone(),
                step: run.step,
                waited: now - run.since,
                last_story_line: run.last_story_line,
                gate_open: run.gate_open,
                stopped: run.stopped,
                cinematic: run.cinematic.as_ref().map(|scene| SavedCinematic {
                    skippable: scene.skippable,
                    age: now - scene.armed_at,
                    ended: scene.ended,
                }),
            })
            .collect()
    }

    /// The scene endings not announced yet, for a save.
    pub(crate) fn saved_cinematic_endings(&self) -> Vec<SavedCinematicEnding> {
        self.cinematic_endings
            .iter()
            .map(|ending| SavedCinematicEnding {
                key: ending.key.clone(),
                skipped: ending.skipped,
            })
            .collect()
    }

    /// The title card on screen with its age, for a save; `None` once its
    /// hold ran out.
    pub(crate) fn saved_cinematic_title(&self) -> Option<SavedCinematicTitle> {
        let (config, posted_at) = self.cinematic_title.as_ref()?;
        let age = self.scenario_elapsed - posted_at;
        (age < f64::from(config.seconds)).then(|| SavedCinematicTitle {
            config: config.clone(),
            age,
        })
    }

    /// The screen effect that plays with its age, for a save; `None` once its
    /// time ran out.
    pub(crate) fn saved_screen_effect(&self) -> Option<SavedScreenEffect> {
        let (config, since) = self.screen_effect.as_ref()?;
        let age = self.scenario_elapsed - since;
        (age < f64::from(config.seconds)).then(|| SavedScreenEffect {
            config: config.clone(),
            age,
        })
    }

    /// Put a saved scenario's state back, after the scenario's shape
    /// (watches, wake profile) is configured and before its first event
    /// fires.
    ///
    /// The clock is set first, so every timer is rebased on it: a timer that
    /// had `remaining` seconds left ends `remaining` seconds of scenario
    /// time after the resume. Each sequence and cinematic is rebased the
    /// same way: its step has waited as long as it had, and a scene's skip
    /// hold-off and the title card keep their ages. Variables go through [`Self::insert_variable`],
    /// so the restored names count as written and the first `OnUpdate` pulse
    /// wakes for them.
    pub fn restore(&mut self, saved: &SavedScenario) {
        self.scenario_elapsed = saved.elapsed;
        self.query_values.insert(
            QueryConfig::Scenario(ScenarioQuery {
                property: ScenarioProperty::Elapsed,
            }),
            VariableLiteral::Number(self.scenario_elapsed),
        );
        self.publish_watches();
        self.wake_checked_at = self.scenario_elapsed;
        for (key, value) in &saved.variables {
            self.insert_variable(key.clone(), value.clone());
        }
        self.objectives = saved.objectives.clone();
        self.completed_objectives = saved.completed_objectives.clone();
        self.story_messages = saved.story.clone();
        self.hud_readouts = saved.readouts.clone();
        self.timers = saved
            .timers
            .iter()
            .map(|(key, remaining)| (key.clone(), self.scenario_elapsed + remaining))
            .collect();
        let now = self.scenario_elapsed;
        self.sequences = saved
            .sequences
            .iter()
            .map(|run| SequenceRun {
                key: run.key.clone(),
                steps: Arc::new(run.steps.clone()),
                step: run.step,
                since: now - run.waited,
                last_story_line: run
                    .last_story_line
                    .filter(|&index| index < saved.story.len()),
                gate_open: run.gate_open,
                stopped: run.stopped,
                cinematic: run.cinematic.map(|scene| CinematicRun {
                    of_outcome: false,
                    skippable: scene.skippable && self.may_be_skipped(&run.key, &run.steps),
                    first_line: first_line_since(&saved.story, now - scene.age),
                    armed_at: now - scene.age,
                    ended: scene.ended,
                }),
            })
            .collect();
        self.cinematic_endings = saved
            .cinematic_endings
            .iter()
            .map(|ending| CinematicEnding {
                key: ending.key.clone(),
                skipped: ending.skipped,
            })
            .collect();
        self.cinematic_title = saved
            .cinematic_title
            .as_ref()
            .map(|title| (title.config.clone(), now - title.age));
        self.screen_effect = saved
            .screen_effect
            .as_ref()
            .map(|effect| (effect.config.clone(), now - effect.age));
        // The voice of the running pulse is saved with the other voices.
        if let Some(SavedScreenEffect { config, age }) = &saved.screen_effect {
            #[expect(clippy::cast_possible_truncation, reason = "an age in seconds")]
            let age = *age as f32;
            self.screen_effect_calls = config.pulses_started(age);
            self.screen_effect_ringing.clone_from(&config.sound);
        }
        // A save from before the scenario held a `PickOne` has no stream; the
        // one the loader forked for this run stays.
        if let Some(rng) = &saved.pick_rng {
            self.pick_rng = Some(rng.clone());
        }
    }

    /// Advance the pause-frozen scenario time.
    pub(crate) fn advance_scenario_elapsed(&mut self, delta: f64) {
        self.scenario_elapsed += delta;
        self.query_values.insert(
            QueryConfig::Scenario(ScenarioQuery {
                property: ScenarioProperty::Elapsed,
            }),
            VariableLiteral::Number(self.scenario_elapsed),
        );
        self.publish_watches();
    }

    /// Replace sampled entity query values, then publish all watches. A
    /// query absent from `samples` becomes unavailable.
    pub(crate) fn sample_entity_queries(&mut self, samples: HashMap<EntityQuery, VariableLiteral>) {
        self.query_values
            .retain(|query, _| matches!(query, QueryConfig::Scenario(_)));
        for (query, value) in samples {
            self.query_values.insert(QueryConfig::Entity(query), value);
        }
        self.publish_watches();
    }

    /// The sector [`Self::sample_sector`] last published, or `None` when the
    /// loaded scenario has heard of none.
    pub fn sampled_sector(&self) -> Option<SectorCoord> {
        self.sector
    }

    /// Publish the generated-world sector the player stands in as the value
    /// of the `scenario.sector` query (its slug, as text), then publish all
    /// watches.
    ///
    /// The value lives in `nova_world`, above this crate, so its sampler
    /// calls this. Teardown forgets the sector with the other query values; a
    /// `Void` world never calls it, and the query stays unavailable there.
    pub fn sample_sector(&mut self, sector: SectorCoord) {
        self.sector = Some(sector);
        self.query_values.insert(
            QueryConfig::Scenario(ScenarioQuery {
                property: ScenarioProperty::Sector,
            }),
            VariableLiteral::String(sector.slug()),
        );
        self.publish_watches();
    }

    /// Publish how the player looks out of the ship as the value of the
    /// `scenario.view` query, then publish all watches. A view that did not
    /// change costs one lookup.
    pub(crate) fn sample_view(&mut self, view: &str) {
        let query = QueryConfig::Scenario(ScenarioQuery {
            property: ScenarioProperty::View,
        });
        if matches!(self.query_values.get(&query), Some(VariableLiteral::String(last)) if last == view)
        {
            return;
        }
        self.query_values
            .insert(query, VariableLiteral::String(view.to_string()));
        self.publish_watches();
    }

    /// Publish whether anybody talks as the value of the `scenario.talking`
    /// query, then publish all watches when it changed.
    fn sample_talking(&mut self, talking: bool) {
        let query = QueryConfig::Scenario(ScenarioQuery {
            property: ScenarioProperty::Talking,
        });
        if matches!(self.query_values.get(&query), Some(VariableLiteral::Boolean(last)) if *last == talking)
        {
            return;
        }
        self.query_values
            .insert(query, VariableLiteral::Boolean(talking));
        self.publish_watches();
    }

    /// Read a typed query from the current coherent world snapshot.
    pub fn query_value(&self, query: &QueryConfig) -> Option<&VariableLiteral> {
        self.query_values.get(query)
    }

    /// Read-only iteration over all scenario variables (unordered). For
    /// observers that snapshot the variable state - the run-timeline recorder
    /// (nova_probe) diffs successive snapshots to log changes - without
    /// exposing the map for mutation.
    pub fn variables(&self) -> impl Iterator<Item = (&String, &VariableLiteral)> {
        self.variables.iter().chain(self.watched_values.iter())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The queued-command flush is CHUNKED, not drained. Five commands costing
    /// 2 ms each cannot fit in the 3 ms budget, so the batch takes several
    /// runs - which is the point: the old single `queue.apply` paid a shipped
    /// chapter's whole spawn burst as ONE ~300 ms frame. While commands remain
    /// the event world reports itself SETTLING, and every command still lands
    /// exactly once, in push order.
    ///
    /// Fail-first: the pre-change flush applies all five in the first run, so
    /// both the "not all applied yet" and the "settling" asserts fail.
    #[test]
    fn the_spawn_flush_is_chunked_across_runs() {
        use std::sync::{Arc, Mutex};

        let mut world = World::new();
        world.init_resource::<NovaEventWorld>();
        world.init_resource::<GameObjectives>();

        let applied: Arc<Mutex<Vec<usize>>> = Arc::default();
        {
            let mut event_world = world.resource_mut::<NovaEventWorld>();
            for index in 0..5 {
                let applied = applied.clone();
                event_world.push_command(move |commands| {
                    commands.queue(move |_: &mut World| {
                        // Each object costs a little under the frame budget, so
                        // no single run can take the whole batch.
                        std::thread::sleep(Duration::from_millis(2));
                        applied.lock().unwrap().push(index);
                    });
                });
            }
        }
        assert!(
            world.resource::<NovaEventWorld>().is_settling(),
            "a queued batch reports the world as settling"
        );

        NovaEventWorld::state_to_world_system(&mut world);
        assert!(
            applied.lock().unwrap().len() < 5,
            "one run must not swallow the whole batch (got {:?})",
            applied.lock().unwrap()
        );
        assert!(
            world.resource::<NovaEventWorld>().is_settling(),
            "the world is still settling with commands left"
        );

        let mut runs = 1;
        while world.resource::<NovaEventWorld>().is_settling() {
            NovaEventWorld::state_to_world_system(&mut world);
            runs += 1;
            assert!(runs < 100, "the drain must terminate");
        }

        assert!(runs >= 2, "the batch spanned {runs} run(s)");
        assert_eq!(
            *applied.lock().unwrap(),
            vec![0, 1, 2, 3, 4],
            "every command lands exactly once, in push order"
        );
        assert!(
            !world.resource::<NovaEventWorld>().is_settling(),
            "an empty queue means the world is live"
        );
    }

    /// A command costing MORE than the whole budget still lands: the drain
    /// always applies at least one per run, so an expensive object overruns by
    /// its own cost instead of deadlocking the queue behind it.
    #[test]
    fn an_over_budget_command_still_lands() {
        use std::sync::{Arc, Mutex};

        let mut world = World::new();
        world.init_resource::<NovaEventWorld>();
        world.init_resource::<GameObjectives>();

        let applied: Arc<Mutex<bool>> = Arc::default();
        {
            let flag = applied.clone();
            world
                .resource_mut::<NovaEventWorld>()
                .push_command(move |commands| {
                    commands.queue(move |_: &mut World| {
                        std::thread::sleep(SPAWN_DRAIN_BUDGET * 2);
                        *flag.lock().unwrap() = true;
                    });
                });
        }

        NovaEventWorld::state_to_world_system(&mut world);
        assert!(*applied.lock().unwrap(), "the over-budget command applied");
        assert!(!world.resource::<NovaEventWorld>().is_settling());
    }

    /// A slow frame widens the budget to a share of itself: behind a
    /// one-second frame, a queue that would take several fast frames lands in
    /// one run.
    #[test]
    fn a_slow_frame_drains_a_share_of_itself() {
        use std::sync::{Arc, Mutex};

        let mut world = World::new();
        world.init_resource::<NovaEventWorld>();
        world.init_resource::<GameObjectives>();
        let mut clock = Time::<Real>::default();
        clock.advance_by(Duration::from_secs(1));
        world.insert_resource(clock);

        let landed: Arc<Mutex<u32>> = Arc::default();
        for _ in 0..10 {
            let count = landed.clone();
            world
                .resource_mut::<NovaEventWorld>()
                .push_command(move |commands| {
                    commands.queue(move |_: &mut World| {
                        std::thread::sleep(SPAWN_DRAIN_BUDGET);
                        *count.lock().unwrap() += 1;
                    });
                });
        }

        NovaEventWorld::state_to_world_system(&mut world);
        assert_eq!(
            *landed.lock().unwrap(),
            10,
            "a fifth of a one-second frame lands ten budget-sized commands in one run"
        );
        assert!(!world.resource::<NovaEventWorld>().is_settling());
    }

    #[test]
    fn watched_names_are_read_only_and_share_normal_lookup() {
        let mut world = NovaEventWorld::default();
        world.set_watches(
            vec![WatchConfig {
                variable: "elapsed".to_string(),
                query: QueryConfig::Scenario(ScenarioQuery {
                    property: ScenarioProperty::Elapsed,
                }),
            }],
            Vec::new(),
        );
        world.advance_scenario_elapsed(3.0);
        world.sample_entity_queries(HashMap::new());
        assert_eq!(
            world.get_variable("elapsed"),
            Some(&VariableLiteral::Number(3.0))
        );

        world.insert_variable("elapsed".to_string(), VariableLiteral::Number(99.0));
        assert_eq!(
            world.get_variable("elapsed"),
            Some(&VariableLiteral::Number(3.0)),
            "mutable writes cannot replace a watched value"
        );
    }

    /// The delayed non-lingering cut: the switch holds for the authored delay
    /// while the world keeps running, then fires. The fail-first is the first
    /// assert - today's instant cut would have switched on the first update.
    #[test]
    fn a_delayed_cut_holds_then_switches() {
        use core::time::Duration;

        use bevy::time::TimeUpdateStrategy;

        #[derive(Resource, Default)]
        struct Loads(usize);

        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            0.5,
        )));
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<nova_gameplay::prelude::GameObjectives>();
        app.init_resource::<Loads>();
        let mut scenarios = GameScenarios::default();
        scenarios.insert(
            "next_up".to_string(),
            crate::loader::ScenarioConfig {
                id: "next_up".to_string(),
                name: "Next".to_string(),
                description: String::new(),
                cubemap: "self://sky.png".into(),
                thumbnail: None,
                role: ScenarioRole::Chapter,
                world: crate::loader::ScenarioWorldType::void(
                    &nova_gameplay::prelude::InterfaceFeatureType::VOID_WORLD,
                ),
                skybox_brightness: nova_ship::prelude::DEFAULT_SKYBOX_BRIGHTNESS,
                keys: None,
                music: None,
                watches: vec![],
                events: vec![],
            },
        );
        app.insert_resource(scenarios);
        app.add_observer(|_: On<LoadScenario>, mut loads: ResMut<Loads>| loads.0 += 1);
        app.add_systems(Update, NovaEventWorld::state_to_world_system);

        {
            let mut world = app.world_mut().resource_mut::<NovaEventWorld>();
            let action = NextScenarioActionConfig {
                scenario_id: "next_up".to_string(),
                linger: false,
                delay: Some(2.0),
            };
            use nova_events::prelude::EventAction;
            action.action(&mut world, &default());
        }

        // ~1s in (0.25s measured/update): still holding.
        for _ in 0..4 {
            app.update();
        }
        assert_eq!(
            app.world().resource::<Loads>().0,
            0,
            "the delayed cut must NOT switch inside its window (the \
             pre-change instant cut fails here)"
        );
        // Past 2s: the cut fires exactly once.
        for _ in 0..8 {
            app.update();
        }
        assert_eq!(app.world().resource::<Loads>().0, 1, "the cut fired once");
        assert!(
            app.world()
                .resource::<NovaEventWorld>()
                .next_scenario
                .is_none(),
            "the request was consumed"
        );
    }

    /// A `NextScenario` switch loads with the launch the live scenario was
    /// started for: an editor Play range's Retry stays an editor Play load,
    /// and with no launch recorded the switch is strict.
    #[test]
    fn a_next_scenario_switch_keeps_the_launch_it_runs_in() {
        #[derive(Resource, Default)]
        struct Launches(Vec<HullAdmissionType>);

        let switch = |launch: Option<LaunchAdmission>| {
            let mut app = App::new();
            app.add_plugins(MinimalPlugins);
            app.init_resource::<NovaEventWorld>();
            app.init_resource::<nova_gameplay::prelude::GameObjectives>();
            app.init_resource::<Launches>();
            if let Some(launch) = launch {
                app.insert_resource(launch);
            }
            let mut scenarios = GameScenarios::default();
            scenarios.insert(
                "range".to_string(),
                crate::loader::ScenarioConfig::new(
                    "range".to_string(),
                    "Range".to_string(),
                    "self://sky.png".into(),
                    crate::loader::ScenarioWorldType::void(
                        &nova_gameplay::prelude::InterfaceFeatureType::VOID_WORLD,
                    ),
                ),
            );
            app.insert_resource(scenarios);
            app.add_observer(|load: On<LoadScenario>, mut launches: ResMut<Launches>| {
                launches.0.push(load.1);
            });
            app.add_systems(Update, NovaEventWorld::state_to_world_system);
            {
                let mut world = app.world_mut().resource_mut::<NovaEventWorld>();
                let action = NextScenarioActionConfig {
                    scenario_id: "range".to_string(),
                    linger: false,
                    delay: None,
                };
                use nova_events::prelude::EventAction;
                action.action(&mut world, &default());
            }
            app.update();
            app.world_mut().remove_resource::<Launches>().unwrap().0
        };

        assert_eq!(
            switch(Some(LaunchAdmission(HullAdmissionType::EditorPlay))),
            vec![HullAdmissionType::EditorPlay]
        );
        assert_eq!(
            switch(Some(LaunchAdmission(HullAdmissionType::Strict))),
            vec![HullAdmissionType::Strict]
        );
        assert_eq!(switch(None), vec![HullAdmissionType::Strict]);
    }

    /// the command flush must keep RUNNING through the delay window (the tick
    /// must not early-return past it) - a command queued mid-window applies
    /// before the cut. Mutation-proven: an early return while waiting fails
    /// this test.
    #[test]
    fn the_command_flush_runs_through_the_delay_window() {
        use core::time::Duration;

        use bevy::time::TimeUpdateStrategy;

        #[derive(Resource, Default)]
        struct Applied(bool);

        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            0.5,
        )));
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<nova_gameplay::prelude::GameObjectives>();
        app.init_resource::<Applied>();
        app.insert_resource(GameScenarios::default());
        app.add_systems(Update, NovaEventWorld::state_to_world_system);

        {
            let mut world = app.world_mut().resource_mut::<NovaEventWorld>();
            use nova_events::prelude::EventAction;
            NextScenarioActionConfig {
                scenario_id: "never_loads".to_string(),
                linger: false,
                delay: Some(30.0),
            }
            .action(&mut world, &default());
            world.push_command(|commands| {
                commands.queue(|world: &mut World| {
                    world.resource_mut::<Applied>().0 = true;
                });
            });
        }
        app.update();
        assert!(
            app.world().resource::<Applied>().0,
            "a command queued mid-window must apply long before the cut \
             (an early return while waiting starves the flush)"
        );
    }

    /// an authored absurd delay must not panic Timer construction - the apply
    /// finite-checks and caps it.
    #[test]
    fn absurd_delays_are_capped_not_panics() {
        use nova_events::prelude::EventAction;
        let mut world = NovaEventWorld::default();
        NextScenarioActionConfig {
            scenario_id: "x".to_string(),
            linger: false,
            delay: Some(1e30),
        }
        .action(&mut world, &default());
        let timer = world.next_scenario_delay.as_ref().expect("armed, capped");
        assert!(timer.duration().as_secs_f32() <= 300.0);

        NextScenarioActionConfig {
            scenario_id: "x".to_string(),
            linger: false,
            delay: Some(f32::INFINITY),
        }
        .action(&mut world, &default());
        assert!(
            world.next_scenario_delay.is_none(),
            "non-finite delays arm nothing"
        );
    }

    /// releasing skips a pending delayed cut - Enter during the window jumps
    /// the beat instead of a silent no-op.
    #[test]
    fn release_skips_the_pending_delay() {
        use nova_events::prelude::EventAction;
        let mut world = NovaEventWorld::default();
        NextScenarioActionConfig {
            scenario_id: "x".to_string(),
            linger: false,
            delay: Some(30.0),
        }
        .action(&mut world, &default());
        assert!(world.next_scenario_delay.is_some());
        assert!(world.release_lingering_next());
        assert!(
            world.next_scenario_delay.is_none(),
            "release clears the delay so the next sync switches at once"
        );
    }

    /// clear() (teardown) drops a pending delayed cut with the request.
    #[test]
    fn clear_drops_the_pending_delayed_cut() {
        let mut world = NovaEventWorld::default();
        use nova_events::prelude::EventAction;
        NextScenarioActionConfig {
            scenario_id: "x".to_string(),
            linger: false,
            delay: Some(9.0),
        }
        .action(&mut world, &default());
        assert!(world.next_scenario_delay.is_some(), "armed");
        world.clear();
        assert!(world.next_scenario.is_none());
        assert!(
            world.next_scenario_delay.is_none(),
            "teardown drops the clock"
        );
    }

    /// A backdrop's done report stands until teardown, and no longer: the
    /// menu's cut loads the successor, and that load must retire the report
    /// so the old act cannot ask for a second cut.
    #[test]
    fn a_backdrop_done_report_stands_until_teardown() {
        use nova_events::prelude::EventAction;
        let mut world = NovaEventWorld::default();
        assert!(!world.backdrop_done());
        BackdropDoneActionConfig.action(&mut world, &default());
        BackdropDoneActionConfig.action(&mut world, &default());
        assert!(world.backdrop_done(), "a repeat report keeps the one flag");
        world.clear();
        assert!(!world.backdrop_done(), "teardown retires the report");
    }

    /// The story log syncs into the HUD's StoryFeed with the same
    /// write-on-diff discipline as objectives, clears with the event world
    /// (the teardown reset class), and the sync is a no-op - not a panic -
    /// when the rig has no StoryFeed at all (headless event-world rigs).
    #[test]
    fn story_messages_sync_clear_and_tolerate_a_missing_feed() {
        #[derive(Resource, Default)]
        struct FeedChanges(usize);

        let mut app = App::new();
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<GameObjectives>();
        app.init_resource::<StoryFeed>();
        app.init_resource::<FeedChanges>();
        app.add_systems(
            Update,
            (
                NovaEventWorld::state_to_world_system,
                (|mut changes: ResMut<FeedChanges>| changes.0 += 1)
                    .run_if(resource_changed::<StoryFeed>),
            )
                .chain(),
        );

        app.world_mut()
            .resource_mut::<NovaEventWorld>()
            .push_narrative_cue(NarrativeCueActionConfig {
                objective: None,
                speaker: "Alpha".to_string(),
                text: "Strip it clean.".to_string(),
                hint: None,
                dwell: None,
                icon: None,
            });
        for _ in 0..5 {
            app.update();
        }
        {
            let feed = app.world().resource::<StoryFeed>();
            assert_eq!(feed.0.len(), 1, "the pushed line synced into the feed");
            assert_eq!(feed.0[0].speaker, "Alpha");
            assert_eq!(feed.0[0].text, "Strip it clean.");
        }
        let after_first = app.world().resource::<FeedChanges>().0;
        assert!(
            after_first <= 2,
            "an unchanged log must not re-flag the feed, got {after_first} changes"
        );

        // Teardown: the event-world clear empties the feed on the next sync.
        app.world_mut().resource_mut::<NovaEventWorld>().clear();
        app.update();
        assert!(
            app.world().resource::<StoryFeed>().0.is_empty(),
            "clearing the event world must empty the feed (no leaked lines)"
        );

        // A rig WITHOUT the feed: the sync must skip, not panic.
        let mut bare = App::new();
        bare.init_resource::<NovaEventWorld>();
        bare.init_resource::<GameObjectives>();
        bare.add_systems(Update, NovaEventWorld::state_to_world_system);
        bare.world_mut()
            .resource_mut::<NovaEventWorld>()
            .push_narrative_cue(NarrativeCueActionConfig {
                objective: None,
                speaker: "Alpha".to_string(),
                text: "No HUD here.".to_string(),
                hint: None,
                dwell: None,
                icon: None,
            });
        bare.update();
    }

    /// The authored per-line dwell rides the sync into the HUD line.
    #[test]
    fn story_sync_carries_the_authored_dwell() {
        let mut app = App::new();
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<GameObjectives>();
        app.init_resource::<StoryFeed>();
        app.add_systems(Update, NovaEventWorld::state_to_world_system);
        app.world_mut()
            .resource_mut::<NovaEventWorld>()
            .push_narrative_cue(NarrativeCueActionConfig {
                objective: None,
                speaker: "Alpha".to_string(),
                text: "Read this slowly.".to_string(),
                hint: None,
                dwell: Some(12.0),
                icon: None,
            });
        for _ in 0..5 {
            app.update();
        }
        let feed = app.world().resource::<StoryFeed>();
        assert_eq!(feed.0.len(), 1);
        assert_eq!(
            feed.0[0].dwell,
            Some(12.0),
            "the sync must carry the authored hold to the panel"
        );
    }

    /// The authored comms icon rides the sync into the HUD line, using the same
    /// `AssetRef<Image>` path object the scenario action parsed.
    #[test]
    fn story_sync_carries_the_authored_icon() {
        let mut app = App::new();
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<GameObjectives>();
        app.init_resource::<StoryFeed>();
        app.add_systems(Update, NovaEventWorld::state_to_world_system);
        app.world_mut()
            .resource_mut::<NovaEventWorld>()
            .push_narrative_cue(NarrativeCueActionConfig {
                objective: None,
                speaker: "Alpha".to_string(),
                text: "Look at me.".to_string(),
                hint: None,
                dwell: None,
                icon: Some(AssetRef::from("self://icons/alpha.png")),
            });
        for _ in 0..5 {
            app.update();
        }
        let feed = app.world().resource::<StoryFeed>();
        assert_eq!(feed.0.len(), 1);
        assert_eq!(
            feed.0[0].icon.as_ref().and_then(|icon| icon.path()),
            Some("self://icons/alpha.png"),
            "the sync must carry the authored icon to the panel"
        );
    }

    /// The objectives sync is write-on-diff: with the OnUpdate pulse keeping
    /// the event queue warm, state_to_world runs every frame, and a blind
    /// clear+extend would flag GameObjectives changed per frame - the
    /// objectives panel (gated on resource_changed) would tear down and rebuild
    /// its text lines every frame. Count actual change-detections across
    /// repeated syncs: one per real change, not one per run.
    #[test]
    fn unchanged_objectives_do_not_flag_the_resource() {
        #[derive(Resource, Default)]
        struct Rebuilds(usize);

        let mut app = App::new();
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<GameObjectives>();
        app.init_resource::<Rebuilds>();
        app.add_systems(
            Update,
            (
                NovaEventWorld::state_to_world_system,
                (|mut rebuilds: ResMut<Rebuilds>| rebuilds.0 += 1)
                    .run_if(resource_changed::<GameObjectives>),
            )
                .chain(),
        );

        app.world_mut()
            .resource_mut::<NovaEventWorld>()
            .push_objective(ObjectiveActionConfig::new("b1", "Burn for Beacon 1"));

        for _ in 0..5 {
            app.update();
        }
        // One rebuild for the initial resource insert/change, not five.
        // (resource_changed also fires on the very first frame after
        // init, so allow the init tick plus the real change.)
        let after_first = app.world().resource::<Rebuilds>().0;
        assert!(
            after_first <= 2,
            "unchanged objectives must not re-flag the resource, got {} rebuilds",
            after_first
        );

        // A REAL change still lands exactly once more.
        app.world_mut()
            .resource_mut::<NovaEventWorld>()
            .remove_objective("b1");
        app.world_mut()
            .resource_mut::<NovaEventWorld>()
            .push_objective(ObjectiveActionConfig::new("b1", "Recovered: 1/3"));
        for _ in 0..5 {
            app.update();
        }
        let after_second = app.world().resource::<Rebuilds>().0;
        assert_eq!(
            after_second,
            after_first + 1,
            "a real objective change lands exactly one rebuild"
        );
    }

    /// A completed objective goes to the completed list, a count that is
    /// completed and posted again with new text stays open, and a teardown
    /// empties both lists.
    #[test]
    fn a_completed_objective_is_listed_until_the_scenario_ends() {
        let mut app = App::new();
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<GameObjectives>();
        app.add_systems(Update, NovaEventWorld::state_to_world_system);
        let texts = |app: &mut App| {
            app.update();
            let shown = app.world().resource::<GameObjectives>();
            let read = |list: &[Objective]| -> Vec<String> {
                list.iter().map(|one| one.message.clone()).collect()
            };
            (read(&shown.objectives), read(&shown.completed))
        };
        let state = |app: &mut App, act: fn(&mut NovaEventWorld)| {
            act(&mut app.world_mut().resource_mut::<NovaEventWorld>());
        };

        state(&mut app, |world| {
            world.push_objective(ObjectiveActionConfig::new("lock", "Lock the wreck"));
            world.push_objective(ObjectiveActionConfig::new("count", "Recovered: 0/3"));
        });
        state(&mut app, |world| world.remove_objective("lock"));
        assert_eq!(
            texts(&mut app),
            (vec!["Recovered: 0/3".into()], vec!["Lock the wreck".into()])
        );

        state(&mut app, |world| {
            world.remove_objective("count");
            world.push_objective(ObjectiveActionConfig::new("count", "Recovered: 1/3"));
        });
        assert_eq!(
            texts(&mut app),
            (vec!["Recovered: 1/3".into()], vec!["Lock the wreck".into()])
        );

        state(&mut app, |world| world.remove_objective("count"));
        assert_eq!(
            texts(&mut app),
            (
                vec![],
                vec!["Lock the wreck".into(), "Recovered: 1/3".into()]
            )
        );

        state(&mut app, NovaEventWorld::clear);
        assert_eq!(texts(&mut app), (vec![], vec![]));
    }

    /// The HUD is told the skip is live only while a scene is offering it, and
    /// which action leaves the scene. A prompt left up after the scene ended
    /// offers the player a key that does nothing.
    /// A scene whose step blew its deadline is NOT running: it has already
    /// reported its ending and advances no further. It keeps its key so the
    /// authoring bug cannot be restarted away, and the refusal has to say which
    /// of the two it is - "already running" sent the author looking for a live
    /// sequence that is not there.
    #[test]
    fn a_deadlined_scene_refuses_a_restart_as_stopped_not_running() {
        let mut world = NovaEventWorld::default();
        assert_eq!(
            world.sequence_key_state("strike"),
            SequenceKeyState::Free,
            "an unused key is free"
        );

        world.start_cinematic(
            "strike".to_string(),
            Arc::new(vec![SequenceStepConfig {
                until: Some(SequenceGateConfig {
                    name: EventConfig::OnDestroyed,
                    filters: Vec::new(),
                }),
                deadline: Some(2.0),
                ..default()
            }]),
            false,
        );
        assert_eq!(
            world.sequence_key_state("strike"),
            SequenceKeyState::Running
        );

        // The gate never opens, so the deadline stops the run and the scene
        // reports its one ending.
        world.advance_scenario_elapsed(3.0);
        let now = world.scenario_elapsed();
        assert!(world.take_ready_sequence_step(now).is_none());
        assert_eq!(
            world.drain_cinematic_endings().len(),
            1,
            "a stuck scene still gives the camera back"
        );
        assert_eq!(
            world.sequence_key_state("strike"),
            SequenceKeyState::Stopped,
            "the key stays occupied, but the run is stopped rather than running"
        );

        world.start_cinematic("strike".to_string(), Arc::new(Vec::new()), false);
        assert_eq!(
            world.sequence_key_state("strike"),
            SequenceKeyState::Stopped,
            "the restart is still refused, and still refused as a STOPPED run"
        );
    }

    #[test]
    fn the_skip_prompt_follows_the_scene_that_offers_it() {
        let mut app = App::new();
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<GameObjectives>();
        app.init_resource::<CinematicPrompt>();
        app.add_systems(Update, NovaEventWorld::state_to_world_system);

        {
            let mut world = app.world_mut().resource_mut::<NovaEventWorld>();
            world.start_cinematic(
                "strike".to_string(),
                Arc::new(vec![SequenceStepConfig {
                    after: Some(30.0),
                    ..default()
                }]),
                true,
            );
        }
        app.update();
        assert!(
            app.world()
                .resource::<CinematicPrompt>()
                .skip_action
                .is_none(),
            "the hold-off has not passed, so nothing is offered yet"
        );
        assert!(app.world().resource::<CinematicPrompt>().playing);

        app.world_mut()
            .resource_mut::<NovaEventWorld>()
            .advance_scenario_elapsed(CINEMATIC_SKIP_ARM_SECONDS);
        app.update();
        assert_eq!(
            app.world()
                .resource::<CinematicPrompt>()
                .skip_action
                .as_deref(),
            Some(CINEMATIC_SKIP_ACTION),
            "the prompt names the action, so the HUD can print the live binding"
        );

        app.world_mut()
            .resource_mut::<NovaEventWorld>()
            .skip_cinematic();
        app.update();
        assert!(
            app.world()
                .resource::<CinematicPrompt>()
                .skip_action
                .is_none(),
            "the offer goes with the scene"
        );
        assert!(!app.world().resource::<CinematicPrompt>().playing);
    }

    /// A saved timer keeps the seconds it had LEFT, not its deadline: a save
    /// at 15 s with 25 s left ends 25 s after the resume whatever the clock
    /// reads then. Restoring the deadline instead would end it 25 s early on
    /// a resume whose clock starts over, or never on one that starts later.
    #[test]
    fn a_restored_timer_ends_its_remaining_seconds_after_the_resume() {
        let mut saved_run = NovaEventWorld::default();
        saved_run.advance_scenario_elapsed(10.0);
        assert!(saved_run.start_timer("fuse".to_string(), 30.0));
        saved_run.advance_scenario_elapsed(5.0);
        assert_eq!(saved_run.timer_remaining("fuse"), Some(25.0));

        let saved = SavedScenario {
            scenario_id: "test".to_string(),
            elapsed: saved_run.scenario_elapsed(),
            timers: saved_run.timers_remaining().collect(),
            ..default()
        };

        let mut resumed = NovaEventWorld::default();
        resumed.restore(&saved);
        assert_eq!(resumed.scenario_elapsed(), 15.0);
        assert_eq!(resumed.timer_remaining("fuse"), Some(25.0));
        assert!(
            resumed.drain_ended_timers(39.9).is_empty(),
            "the fuse has a tenth of a second left"
        );
        assert_eq!(resumed.drain_ended_timers(40.0), vec!["fuse".to_string()]);
    }

    fn save(world: NovaEventWorld) -> (SavedScenario, NovaEventWorld) {
        let mut app = World::new();
        app.insert_resource(world);
        app.init_resource::<SpentHandlers>();
        app.init_resource::<SpentGlobalHandlers>();
        app.init_resource::<GeneratedMarks>();
        let scenario = ScenarioConfig::new(
            "t",
            "T",
            nova_gameplay::prelude::AssetRef::default(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        );
        let saved = SavedScenario::capture(&scenario, &app, default());
        (saved, app.remove_resource::<NovaEventWorld>().unwrap())
    }

    fn beats(afters: &[f64]) -> Arc<Vec<SequenceStepConfig>> {
        Arc::new(
            afters
                .iter()
                .map(|after| SequenceStepConfig {
                    after: Some(*after),
                    ..default()
                })
                .collect(),
        )
    }

    /// A save while a sequence waits on its second beat keeps that beat and
    /// the seconds it has waited, and a save inside a scene keeps the scene,
    /// its skip hold-off and its title card. The resumed run plays beat 2 at
    /// the scenario second the saved run would have. A second save equals
    /// the first.
    #[test]
    fn a_sequence_saved_mid_step_resumes_on_the_same_step() {
        let mut run = NovaEventWorld::default();
        run.start_sequence("briefing".to_string(), beats(&[1.0, 5.0]));
        run.advance_scenario_elapsed(0.5);
        run.start_cinematic("scene".to_string(), beats(&[30.0]), true);
        run.post_cinematic_title(CinematicTitleActionConfig {
            corner: ScreenCornerConfig::default(),
            location: "Meridian".to_string(),
            date: "2481.114".to_string(),
            note: String::new(),
            seconds: 10.0,
        });
        run.post_screen_effect(ScreenEffectActionConfig {
            effect: ScreenEffectType::Alert,
            color: Color::srgb(1.0, 0.1, 0.08),
            intensity: 0.8,
            seconds: 10.0,
            pulses: 10,
            sound: Some(AssetRef::from("sounds/klaxon.wav")),
        });
        run.advance_scenario_elapsed(0.5);
        assert!(run.take_ready_sequence_step(1.0).is_some(), "beat 1 plays");
        assert!(run.take_ready_sequence_step(1.0).is_none());
        run.advance_scenario_elapsed(2.0);
        let (saved, _) = save(run);

        let mut resumed = NovaEventWorld::default();
        resumed.restore(&saved);
        assert_eq!(
            resumed.sequence_step("briefing"),
            Some(1),
            "the Load stands on beat 2"
        );
        assert_eq!(resumed.playing_cinematic(), Some("scene"));
        assert_eq!(
            resumed.skippable_cinematic(),
            Some("scene"),
            "the skip hold-off ran out before the save"
        );
        assert_eq!(
            resumed.cinematic_title().map(|(_, age)| age),
            Some(2.5),
            "the title card keeps its age"
        );
        assert_eq!(
            resumed.screen_effect().map(|(_, age)| age),
            Some(2.5),
            "the screen effect keeps its age"
        );
        assert_eq!(
            resumed.take_screen_effect_sound(),
            ScreenEffectSound::default(),
            "the running pulse does not call again"
        );
        let (again, mut resumed) = save(resumed);
        assert_eq!(
            ron::to_string(&again).unwrap(),
            ron::to_string(&saved).unwrap(),
            "a second save equals the first"
        );

        resumed.advance_scenario_elapsed(2.9);
        assert!(
            resumed.take_ready_sequence_step(5.9).is_none(),
            "beat 2 waits its last tenth of a second"
        );
        resumed.advance_scenario_elapsed(0.1);
        assert!(
            resumed.take_ready_sequence_step(6.0).is_some(),
            "beat 2 plays"
        );
        assert!(resumed.take_ready_sequence_step(6.0).is_none());
        assert_eq!(resumed.sequence_step("briefing"), None, "and the run ends");
    }
}
