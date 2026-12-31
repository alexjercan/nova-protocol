//! The practice level as data: a place, and the list of tasks flown in it.
//!
//! Every level shares one script: post a task, say why, light its key, wait
//! for the event that proves it, take the task down and go on. [`Level`] holds
//! what differs and [`Level::build`] writes the handlers, so a level cannot
//! forget to clear a chip, close an objective or end.

use bevy::prelude::*;
use nova_events::prelude::*;
use nova_gameplay::prelude::*;
use nova_hud::prelude::CINEMATIC_PROMPT_SECS;
use nova_scenario::prelude::*;

use super::{advance, finish, in_beat, on_start, once, shell, BEAT_DONE, VAR_BEAT};
use crate::{
    base_content::scenarios::{marks::Mark, pacing::read_secs},
    scenario_helpers::prelude::*,
};

/// One thing that can happen: an event, and the filters that say which one.
pub(crate) type Way = (EventConfig, Vec<EventFilterConfig>);

/// One task of a level: what the board asks, and the event that proves it.
pub(crate) struct Beat {
    /// The board's one line.
    task: String,
    /// What the dialogue box says when the task goes up, one line at a time.
    says: Vec<&'static str>,
    /// The keybind chips that pulse while the task is up.
    hints: Vec<&'static str>,
    opens: Vec<EventActionConfig>,
    closes: Vec<EventActionConfig>,
    /// What proves the task: any one of these ways.
    done: Vec<Way>,
}

impl Beat {
    pub(crate) fn new(task: impl Into<String>) -> Self {
        Self {
            task: task.into(),
            says: Vec::new(),
            hints: Vec::new(),
            opens: Vec::new(),
            closes: Vec::new(),
            done: Vec::new(),
        }
    }

    /// The level's own voice says `words`.
    pub(crate) fn say(mut self, words: &'static str) -> Self {
        self.says.push(words);
        self
    }

    pub(crate) fn hint(mut self, verb: &'static str) -> Self {
        self.hints.push(verb);
        self
    }

    /// Actions that run when the task goes up.
    pub(crate) fn open(mut self, actions: impl IntoIterator<Item = EventActionConfig>) -> Self {
        self.opens.extend(actions);
        self
    }

    /// Actions that run when the task is done.
    pub(crate) fn close(mut self, actions: impl IntoIterator<Item = EventActionConfig>) -> Self {
        self.closes.extend(actions);
        self
    }

    /// Point the HUD at a body that stands in the level already.
    pub(crate) fn at(self, id: &str, label: &str) -> Self {
        self.open([attach_objective_marker(id, label)])
            .close([detach_objective_marker(id)])
    }

    /// Raise `mark`, and take it down with the task. It proves nothing.
    pub(crate) fn mark(self, mark: &Mark) -> Self {
        self.open(mark.raise()).close(mark.clear())
    }

    /// Raise `mark` and its gate; the ship that flies into it does the task.
    pub(crate) fn reach(self, mark: &Mark) -> Self {
        let entered = mark.entered_by(super::ID_TRAINER);
        self.mark(mark)
            .open([mark.raise_gate()])
            .on(EventConfig::OnEnter, [entered])
    }

    /// The event that proves the task.
    pub(crate) fn on(
        mut self,
        event: EventConfig,
        filters: impl IntoIterator<Item = EventFilterConfig>,
    ) -> Self {
        self.done.push((event, filters.into_iter().collect()));
        self
    }
}

/// One practice level, before its handlers are written.
pub(crate) struct Level {
    pub(crate) id: &'static str,
    pub(crate) name: &'static str,
    /// The one line under the name in the pause menu.
    pub(crate) description: &'static str,
    /// The DEFEAT banner of a lost ship.
    pub(crate) lost: &'static str,
    pub(crate) world: ScenarioWorldType,
    pub(crate) watches: Vec<WatchConfig>,
    /// Everything that stands in the level when it starts.
    pub(crate) stage: Vec<EventActionConfig>,
    pub(crate) beats: Vec<Beat>,
    /// Handlers beside the script: a nudge for a wrong press.
    pub(crate) asides: Vec<ScenarioEventConfig>,
    /// What fails the level beside the loss of the ship: the handler id, the
    /// event, and the DEFEAT banner.
    pub(crate) fails: Vec<(&'static str, Way, &'static str)>,
    /// The closing lines, each with its speaker, and the VICTORY banner.
    pub(crate) won: (&'static [(&'static str, &'static str)], &'static str),
}

/// The Map and Comms, which every level shows, and the `pages` its tasks use.
/// The player gets no tab that the level has no use for.
pub(crate) fn with_pages(pages: &[InterfaceFeatureType]) -> Vec<InterfaceFeatureType> {
    let mut shown = vec![InterfaceFeatureType::Map];
    shown.extend(pages);
    shown.push(InterfaceFeatureType::Comms);
    shown
}

/// A `Void` world that shows the Map, Comms and `pages`.
pub(crate) fn void(pages: &[InterfaceFeatureType]) -> ScenarioWorldType {
    ScenarioWorldType::void(&with_pages(pages))
}

/// The number of a beat as the scenario variable holds it. Beats count from
/// one.
fn number_of(index: usize) -> f64 {
    index as f64 + 1.0
}

fn objective(index: usize) -> String {
    format!("task_{}", index + 1)
}

/// The variable a task with several ways counts in.
fn tally(index: usize) -> String {
    format!("task_{}_count", index + 1)
}

/// Everything that goes up when beat `index` starts.
fn begin(index: usize, beat: &Beat, voice: &'static str) -> Vec<EventActionConfig> {
    let mut actions = vec![advance(number_of(index))];
    if counts(beat) {
        actions.push(set_number(tally(index), 0.0));
    }
    actions.extend(beat.opens.iter().cloned());
    actions.push(post_objective(objective(index), beat.task.clone()));
    actions.extend(beat.hints.iter().map(|verb| show_hint_emphasis(*verb)));
    // All at once: the message box shows them one by one, and drops the rest
    // when a quick player is done with the task.
    actions.extend(beat.says.iter().map(|line| comms(voice, *line)));
    actions
}

/// Whether `beat` ends on any of several events, and not on its one event.
fn counts(beat: &Beat) -> bool {
    beat.done.len() > 1
}

/// How a chapter of a story opens: a title card and a talk over a shot of the
/// player's ship. The player may skip it.
pub(crate) struct Opening {
    /// The name of the chapter, drawn large.
    pub(crate) title: &'static str,
    /// The two lines under it: where, and when.
    pub(crate) lines: [&'static str; 2],
    /// Where the camera hangs, from the player's ship.
    pub(crate) camera: Meters3,
    pub(crate) talk: Vec<(&'static str, &'static str)>,
    /// What else happens in the scene, by seconds from its start: a sound, a
    /// screen effect.
    pub(crate) cues: Vec<(f64, EventActionConfig)>,
}

/// One chapter of a campaign: a level with an opening scene and a voice
/// of its own, which the Scenarios board lists.
pub(crate) struct Chapter {
    pub(crate) level: Level,
    /// Who speaks when a line names nobody.
    pub(crate) voice: &'static str,
    pub(crate) opening: Opening,
    pub(crate) music: ScenarioMusicPolicy,
    /// The chapter that starts after this one is won.
    pub(crate) next: Option<&'static str>,
}

/// The opening scene's key. One per chapter.
const SCENE_OPENING: &str = "opening";
/// How long the title card stays up, its fades included.
const OPENING_CARD_SECONDS: f32 = 5.0;
/// The quiet after the title card, in which the skip prompt leaves too.
const OPENING_SETTLE_SECONDS: f64 = 1.0;
/// When the first line of an opening is said: the title card has the screen to
/// itself, and the talk starts when the card and the skip prompt are gone.
pub(crate) const OPENING_FIRST_AT: f64 = OPENING_CARD_SECONDS as f64 + OPENING_SETTLE_SECONDS;
// The message box stands above the skip prompt and drops when the prompt goes.
const _: () = assert!(
    OPENING_FIRST_AT > CINEMATIC_SKIP_ARM_SECONDS + CINEMATIC_PROMPT_SECS as f64,
    "the first line of an opening must wait until the skip prompt is gone"
);

impl Opening {
    /// The scene itself. What it leaves behind is in [`Opening::over`], which
    /// a skip runs too.
    fn scene(&self) -> Vec<EventActionConfig> {
        let card = title(
            ScreenCornerConfig::TopLeft,
            self.title,
            self.lines[0],
            self.lines[1],
            OPENING_CARD_SECONDS,
        );
        let mut timeline = vec![(0.0, vec![card])];
        timeline.extend(self.cues.iter().map(|(at, cue)| (*at, vec![cue.clone()])));
        let mut at = OPENING_FIRST_AT;
        for (speaker, words) in &self.talk {
            timeline.push((at, vec![comms(*speaker, *words)]));
            at += read_secs(words);
        }
        // The scene holds until the last line is read: the first task goes up
        // when it ends.
        timeline.push((at, vec![]));
        timeline.sort_by(|(one, _), (other, _)| one.total_cmp(other));
        let mut before = 0.0;
        let steps = timeline
            .into_iter()
            .map(|(at, actions)| {
                // A sequence step counts from the step before it. The times are
                // in tenths of a second.
                let after = ((at - before) * 10.0).round() / 10.0;
                before = at;
                step(after, actions)
            })
            .collect();
        vec![
            EventActionConfig::SuspendPlayerControl(SuspendPlayerControlActionConfig),
            EventActionConfig::SetCameraAnchor(SetCameraAnchorActionConfig {
                blend: None,
                anchor: super::ID_TRAINER.to_string(),
                offset: self.camera,
                frame: CameraOffsetFrame::World,
                look_at: CameraLookAtConfig::Object(super::ID_TRAINER.to_string()),
            }),
            cinematic(SCENE_OPENING, true, steps),
        ]
    }

    /// The camera and the helm come back, and `first` goes up.
    fn over(first: Vec<EventActionConfig>) -> ScenarioEventConfig {
        let mut actions = vec![
            EventActionConfig::ReleaseCamera(ReleaseCameraActionConfig),
            EventActionConfig::ResumePlayerControl(ResumePlayerControlActionConfig),
        ];
        actions.extend(first);
        once(
            "opening_over",
            EventConfig::OnCinematicFinished,
            // A ship lost in the scene has already ended the chapter.
            vec![scene(SCENE_OPENING), in_beat(0.0)],
            actions,
        )
    }
}

impl Chapter {
    pub(crate) fn build(self, cubemap: AssetRef<Image>) -> ScenarioConfig {
        let Self {
            level,
            voice,
            opening,
            music,
            next,
        } = self;
        let thumbnail = format!(
            "self://thumbnails/{}.png",
            crate::base_content::base_local_name(level.id)
        );
        ScenarioConfig {
            role: ScenarioRole::Chapter,
            music: Some(music),
            thumbnail: Some(AssetRef::from(thumbnail)),
            ..level.script(voice, opening, next, cubemap)
        }
    }
}

impl Level {
    /// The level's handlers, with `voice` for the lines that name nobody. The
    /// `opening` holds the first task back until its scene is over, and a win
    /// starts `next`.
    fn script(
        self,
        voice: &'static str,
        opening: Opening,
        next: Option<&'static str>,
        cubemap: AssetRef<Image>,
    ) -> ScenarioConfig {
        let Self {
            id,
            name,
            description,
            lost,
            world,
            watches,
            mut stage,
            beats,
            asides,
            fails,
            won,
        } = self;
        let first = begin(0, &beats[0], voice);
        // No task is live yet, and a lost ship must still count.
        stage.push(advance(0.0));
        stage.extend(opening.scene());
        let mut events = vec![on_start(stage), Opening::over(first)];
        // Last task first. Handlers of one event run in this order and see what
        // an earlier one wrote, so the event that ends a task would otherwise
        // count for the next task too.
        for (index, beat) in beats.iter().enumerate().rev() {
            let mut done: Vec<EventActionConfig> = beat
                .hints
                .iter()
                .map(|verb| clear_hint_emphasis(*verb))
                .chain(beat.closes.iter().cloned())
                .collect();
            match beats.get(index + 1) {
                Some(after) => {
                    done.push(complete_objective(objective(index)));
                    done.extend(begin(index + 1, after, voice));
                }
                None => done.extend(finish(&objective(index), won.0, won.1, next)),
            }
            let handler = format!("task_{}_done", index + 1);
            if counts(beat) {
                // One handler per way counts, and one handler closes the
                // task: two closing handlers could close it twice.
                for (event, filters) in &beat.done {
                    let mut filters = filters.clone();
                    filters.push(in_beat(number_of(index)));
                    events.push(ScenarioEventConfig {
                        label: None,
                        position: None,
                        name: *event,
                        once: None,
                        filters,
                        actions: vec![increment_variable(tally(index))],
                    });
                }
                events.push(once(
                    handler,
                    EventConfig::OnUpdate,
                    vec![
                        in_beat(number_of(index)),
                        number_greater_than(tally(index), 0.5),
                    ],
                    done,
                ));
            } else {
                let (event, mut filters) = beat.done.first().cloned().unwrap_or_else(|| {
                    panic!(
                        "'{id}' asks '{}' and names no event that proves it",
                        beat.task
                    )
                });
                filters.push(in_beat(number_of(index)));
                events.push(once(handler, event, filters, done));
            }
        }
        events.extend(asides);
        for (handler, (event, mut filters), message) in fails {
            filters.push(number_less_than(VAR_BEAT, BEAT_DONE));
            events.push(once(handler, event, filters, super::defeat(id, message)));
        }
        ScenarioConfig {
            watches,
            ..shell(id, name, description, cubemap, lost, world, events)
        }
    }
}
