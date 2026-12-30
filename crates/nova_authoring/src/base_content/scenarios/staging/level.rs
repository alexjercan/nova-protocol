//! The practice level as data: a place, and the list of tasks flown in it.
//!
//! Every level shares one script: post a task, say why, light its key, wait
//! for the event that proves it, take the task down and go on. [`Level`] holds
//! what differs and [`Level::build`] writes the handlers, so a level cannot
//! forget to clear a chip, close an objective or end.

use bevy::prelude::*;
use nova_events::prelude::*;
use nova_gameplay::prelude::*;
use nova_scenario::prelude::*;

use super::{advance, finish, in_beat, on_start, once, shell, BEAT_DONE, VAR_BEAT};
use crate::{
    base_content::scenarios::{marks::Mark, pacing::talk},
    scenario_helpers::prelude::*,
};

/// One thing that can happen: an event, and the filters that say which one.
pub(crate) type Way = (EventConfig, Vec<EventFilterConfig>);

/// One line of a task's talk.
#[derive(Clone, Copy)]
struct Line {
    /// Who says it; the level's own voice when nobody is named.
    speaker: Option<&'static str>,
    words: &'static str,
}

/// One task of a level: what the board asks, and the event that proves it.
pub(crate) struct Beat {
    /// The board's one line.
    task: String,
    /// What the dialogue box says when the task goes up, one line at a time.
    says: Vec<Line>,
    /// The keybind chips that pulse while the task is up.
    hints: Vec<&'static str>,
    opens: Vec<EventActionConfig>,
    closes: Vec<EventActionConfig>,
    /// What proves the task. Several ways count together towards `times`.
    done: Vec<Way>,
    times: u32,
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
            times: 1,
        }
    }

    /// The level's own voice says `words`.
    pub(crate) fn say(mut self, words: &'static str) -> Self {
        self.says.push(Line {
            speaker: None,
            words,
        });
        self
    }

    /// `speaker` says `words`.
    pub(crate) fn from(mut self, speaker: &'static str, words: &'static str) -> Self {
        self.says.push(Line {
            speaker: Some(speaker),
            words,
        });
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

    /// Ask for the event this many times.
    pub(crate) fn times(mut self, times: u32) -> Self {
        self.times = times;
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
    /// The closing line, and the VICTORY banner.
    pub(crate) won: (&'static str, &'static str),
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

/// The variable a task asked several times counts in.
fn tally(index: usize) -> String {
    format!("task_{}_count", index + 1)
}

/// A line `speaker` says once, while the numbered beat is live.
pub(crate) fn word(
    id: &'static str,
    beat: u32,
    way: Way,
    speaker: &str,
    line: &str,
) -> ScenarioEventConfig {
    let (event, mut filters) = way;
    filters.push(in_beat(f64::from(beat)));
    once(id, event, filters, vec![comms(speaker, line)])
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
    actions.extend(
        beat.says
            .iter()
            .map(|line| comms(line.speaker.unwrap_or(voice), line.words)),
    );
    actions
}

/// Whether `beat` counts towards a total, or ends on its one event.
fn counts(beat: &Beat) -> bool {
    beat.times > 1 || beat.done.len() > 1
}

/// How a chapter of a story opens: a title card and a talk over a shot of the
/// player's ship. The player may skip it.
pub(crate) struct Opening {
    pub(crate) place: &'static str,
    pub(crate) when: &'static str,
    pub(crate) note: &'static str,
    /// Where the camera hangs, from the player's ship.
    pub(crate) camera: Meters3,
    pub(crate) talk: Vec<(&'static str, &'static str)>,
}

/// One chapter of a tutorial story: a level with an opening scene and a voice
/// of its own, which the Scenarios board lists.
pub(crate) struct Chapter {
    pub(crate) level: Level,
    /// Who speaks when a line names nobody.
    pub(crate) voice: &'static str,
    pub(crate) opening: Opening,
    /// The chapter that starts after this one is won.
    pub(crate) next: Option<&'static str>,
}

/// The opening scene's key. One per chapter.
const SCENE_OPENING: &str = "opening";
/// How long the title card stays up, its fades included.
const OPENING_CARD_SECONDS: f32 = 5.0;
/// When the first line of an opening is said: the title card has the screen to
/// itself, and the talk starts when it is gone.
const OPENING_FIRST_AT: f64 = OPENING_CARD_SECONDS as f64;

impl Opening {
    /// The scene itself. What it leaves behind is in [`Opening::over`], which
    /// a skip runs too.
    fn scene(&self) -> Vec<EventActionConfig> {
        let card = title(
            ScreenCornerConfig::TopLeft,
            self.place,
            self.when,
            self.note,
            OPENING_CARD_SECONDS,
        );
        vec![
            EventActionConfig::SuspendPlayerControl(SuspendPlayerControlActionConfig),
            EventActionConfig::SetCameraAnchor(SetCameraAnchorActionConfig {
                blend: None,
                anchor: super::ID_TRAINER.to_string(),
                offset: self.camera,
                frame: CameraOffsetFrame::World,
                look_at: CameraLookAtConfig::Object(super::ID_TRAINER.to_string()),
            }),
            cinematic(
                SCENE_OPENING,
                true,
                std::iter::once(step(0.0, vec![card]))
                    .chain(talk(OPENING_FIRST_AT, &self.talk))
                    .collect(),
            ),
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
            next,
        } = self;
        let thumbnail = format!(
            "self://thumbnails/{}.png",
            crate::base_content::base_local_name(level.id)
        );
        ScenarioConfig {
            role: ScenarioRole::Chapter,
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
                None => done.extend(finish(voice, &objective(index), won.0, won.1, next)),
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
                        number_greater_than(tally(index), f64::from(beat.times) - 0.5),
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
