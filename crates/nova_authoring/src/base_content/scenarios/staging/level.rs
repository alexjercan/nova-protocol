//! The practice level as data: a place, and the list of tasks flown in it.
//!
//! Every level shares one script: say what to do and why, wait for the event
//! that proves it, and go on. A tip at the end of WICK's words says which keys
//! do it, and leaves with them. Only the large goal that several tasks work for
//! is an objective: a line gives it in gold, and Comms keeps it. [`Chapter`]
//! holds what differs and [`Chapter::build`] writes the handlers, so a level
//! cannot forget to close an objective or end.

use bevy::prelude::*;
use nova_events::prelude::*;
use nova_gameplay::prelude::*;
use nova_hud::prelude::CINEMATIC_PROMPT_SECS;
use nova_input::prelude::message_goal;
use nova_scenario::prelude::*;

use super::{
    advance, cast::ID_TRAINER, finish, in_beat, on_start, once, shell, BEAT_DONE, VAR_BEAT,
};
use crate::{
    base_content::scenarios::{marks::Mark, pacing::line_secs},
    scenario_helpers::prelude::*,
};

/// One thing that can happen: an event, and the filters that say which one.
pub(crate) type Way = (EventConfig, Vec<EventFilterConfig>);

/// One line of a talk: who speaks, and the words.
pub(crate) type Line = (&'static str, &'static str);

/// What the dialogue box says while a task is up.
enum Said {
    /// A line of the level's own voice, or of a named speaker.
    Line(Option<&'static str>, &'static str),
    /// Seconds in which nobody speaks.
    Pause(f64),
}

/// One task of a level: the tip that says how, and the event that proves it.
pub(crate) struct Beat {
    /// Which keys do the task: the last words of its first line. A task that
    /// says nothing at first hands them to the last line before it. Empty when
    /// the line says it all.
    tip: &'static str,
    /// The seconds of quiet between the task before and this one, and the talk
    /// that follows them. The player flies free.
    lull: Option<(f64, &'static [Line])>,
    says: Vec<Said>,
    /// The variable that is one when the last of `says` has been read.
    heard: Option<&'static str>,
    opens: Vec<EventActionConfig>,
    closes: Vec<EventActionConfig>,
    /// What proves the task: any one of these ways.
    done: Vec<Way>,
}

impl Beat {
    pub(crate) fn new(tip: &'static str) -> Self {
        Self {
            tip,
            lull: None,
            says: Vec::new(),
            heard: None,
            opens: Vec::new(),
            closes: Vec::new(),
            done: Vec::new(),
        }
    }

    /// Whether the task starts with a line, which then carries its tip.
    fn speaks_first(&self) -> bool {
        matches!(self.says.first(), Some(Said::Line(..)))
    }

    /// Whether the first line of the task gives a goal.
    fn gives_goal(&self) -> bool {
        matches!(self.says.first(), Some(Said::Line(_, words)) if gives_goal(words))
    }

    /// `words` with the tip after them.
    fn with_tip(&self, words: &str) -> String {
        if self.tip.is_empty() {
            words.to_string()
        } else {
            format!("{words}\n{}", self.tip)
        }
    }

    /// Hold the task back for `quiet` seconds and then for `lines`. The event
    /// that proves the task must not be able to happen in that time.
    pub(crate) fn after(mut self, quiet: f64, lines: &'static [Line]) -> Self {
        self.lull = Some((quiet, lines));
        self
    }

    /// The level's own voice says `words`. The first line of a task may give
    /// the next goal, between `{goal}` and `{/goal}`: it stays on the board
    /// until the next task with a goal, or the end.
    pub(crate) fn say(mut self, words: &'static str) -> Self {
        self.says.push(Said::Line(None, words));
        self
    }

    /// Nobody speaks for `quiet` seconds, then `lines` are said on the way. A
    /// player who is done with the task hears the rest no more.
    pub(crate) fn chat(mut self, quiet: f64, lines: &'static [Line]) -> Self {
        self.says.push(Said::Pause(quiet));
        self.says.extend(
            lines
                .iter()
                .map(|(speaker, words)| Said::Line(Some(*speaker), *words)),
        );
        self
    }

    /// Set `variable` to one when everything the task says has been read.
    pub(crate) fn heard(mut self, variable: &'static str) -> Self {
        self.heard = Some(variable);
        self
    }

    /// The lines of the task with the second each one starts, and the second
    /// the last one has been read.
    fn script(&self, index: usize, voice: &'static str) -> (Vec<(f64, EventActionConfig)>, f64) {
        let mut at = 0.0;
        let mut lines = Vec::new();
        for said in &self.says {
            match said {
                Said::Line(speaker, words) => {
                    let speaker = speaker.unwrap_or(voice);
                    let words = if lines.is_empty() && self.speaks_first() {
                        self.with_tip(words)
                    } else {
                        (*words).to_string()
                    };
                    at_line(&mut lines, &mut at, said_by(speaker, &words, index), &words);
                }
                Said::Pause(quiet) => at += quiet,
            }
        }
        (lines, tenths(at))
    }

    /// Show these keys while this task is active.
    pub(crate) fn ribbon(self, keys: &[&str]) -> Self {
        self.open([EventActionConfig::SetRibbonKeys(
            SetRibbonKeysActionConfig {
                keys: keys.iter().map(|key| (*key).to_string()).collect(),
            },
        )])
        .close([EventActionConfig::SetRibbonKeys(
            SetRibbonKeysActionConfig { keys: Vec::new() },
        )])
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
        let entered = mark.entered_by(ID_TRAINER);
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
    pub(crate) won: (&'static [Line], &'static str),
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

/// The objective of the goal that beat `index` brings.
fn goal_id(index: usize) -> String {
    format!("goal_{}", index + 1)
}

/// Whether `words` give a goal.
fn gives_goal(words: &str) -> bool {
    message_goal(words).is_some()
}

/// The line `words`, and the goal of beat `index` when they give one.
fn said_by(speaker: &str, words: &str, index: usize) -> EventActionConfig {
    if gives_goal(words) {
        comms_with_objective(speaker, words, goal_id(index))
    } else {
        comms(speaker, words)
    }
}

/// Put `line` at the second `at`, and move `at` to when `words` have been read.
fn at_line(
    lines: &mut Vec<(f64, EventActionConfig)>,
    at: &mut f64,
    line: EventActionConfig,
    words: &str,
) {
    lines.push((tenths(*at), line));
    *at += line_secs(words);
}

/// The variable a task with several ways counts in.
fn tally(index: usize) -> String {
    format!("task_{}_count", index + 1)
}

/// The beat variable in the lull before beat `index`.
fn lull_before(index: usize) -> f64 {
    number_of(index) - 0.5
}

/// `seconds` to a tenth: what an author would write.
fn tenths(seconds: f64) -> f64 {
    (seconds * 10.0).round() / 10.0
}

/// The timer of line `line` of a task, or of the lull before it.
fn line_timer(index: usize, when: &str, line: usize) -> String {
    format!("task_{}_{when}_{}", index + 1, line + 1)
}

/// `actions` when the timer `key` runs out, if the level is still at `beat`. A
/// line of a finished task is never said.
fn on_timer(key: String, beat: f64, actions: Vec<EventActionConfig>) -> ScenarioEventConfig {
    once(
        key.clone(),
        EventConfig::OnTimerEnd,
        vec![timer(key), in_beat(beat)],
        actions,
    )
}

/// The lines of the lull before `beat` with the second each one starts, and
/// the second the task goes up.
fn lull_script(quiet: f64, lines: &[Line], beat: &Beat) -> (Vec<(f64, EventActionConfig)>, f64) {
    assert!(
        beat.speaks_first() || !lines.is_empty(),
        "no line carries the tip '{}'",
        beat.tip
    );
    let mut at = quiet;
    let mut said = Vec::new();
    for (line, (speaker, words)) in lines.iter().enumerate() {
        let carries = line + 1 == lines.len() && !beat.speaks_first();
        let words = if carries {
            beat.with_tip(words)
        } else {
            (*words).to_string()
        };
        at_line(&mut said, &mut at, comms(*speaker, words.as_str()), &words);
    }
    (said, tenths(at))
}

/// What leads to beat `index` when the one before it is done: the beat itself,
/// or the lull that holds it back.
fn lead_to(index: usize, beat: &Beat, voice: &'static str) -> Vec<EventActionConfig> {
    let Some((quiet, lines)) = beat.lull else {
        assert!(
            beat.speaks_first(),
            "no line carries the tip '{}'",
            beat.tip
        );
        return begin(index, beat, voice);
    };
    let (said, due) = lull_script(quiet, lines, beat);
    let mut actions = vec![advance(lull_before(index))];
    actions.extend(
        said.iter()
            .enumerate()
            .map(|(line, (at, _))| start_timer(line_timer(index, "lull", line), *at)),
    );
    actions.push(start_timer(line_timer(index, "lull", said.len()), due));
    actions
}

/// The handlers that say the lines of beat `index` and of the lull before it.
fn speech(index: usize, beat: &Beat, voice: &'static str) -> Vec<ScenarioEventConfig> {
    let mut handlers = Vec::new();
    if let Some((quiet, lines)) = beat.lull {
        let (said, _) = lull_script(quiet, lines, beat);
        let last = said.len();
        handlers.extend(said.into_iter().enumerate().map(|(line, (_, words))| {
            on_timer(
                line_timer(index, "lull", line),
                lull_before(index),
                vec![words],
            )
        }));
        handlers.push(on_timer(
            line_timer(index, "lull", last),
            lull_before(index),
            begin(index, beat, voice),
        ));
    }
    let (lines, _) = beat.script(index, voice);
    let last = lines.len();
    for (line, (at, words)) in lines.into_iter().enumerate() {
        if at > 0.0 {
            handlers.push(on_timer(
                line_timer(index, "line", line),
                number_of(index),
                vec![words],
            ));
        }
    }
    if let Some(variable) = beat.heard {
        handlers.push(on_timer(
            line_timer(index, "line", last),
            number_of(index),
            vec![set_number(variable, 1.0)],
        ));
    }
    handlers
}

/// Everything that goes up when beat `index` starts.
fn begin(index: usize, beat: &Beat, voice: &'static str) -> Vec<EventActionConfig> {
    let mut actions = vec![advance(number_of(index))];
    if counts(beat) {
        actions.push(set_number(tally(index), 0.0));
    }
    actions.extend(beat.opens.iter().cloned());
    let (lines, read) = beat.script(index, voice);
    let last = lines.len();
    for (line, (at, words)) in lines.into_iter().enumerate() {
        actions.push(if at > 0.0 {
            start_timer(line_timer(index, "line", line), at)
        } else {
            words
        });
    }
    if beat.heard.is_some() {
        actions.push(start_timer(line_timer(index, "line", last), read));
    }
    actions
}

/// Whether `beat` ends on any of several events, and not on its one event.
fn counts(beat: &Beat) -> bool {
    beat.done.len() > 1
}

/// How a chapter of a story opens: a title card and a talk over a shot of the
/// player's ship. The player may skip it, unless the ship is still arriving: a
/// skipped order would leave it anywhere on its way in.
pub(crate) struct Opening {
    /// The name of the chapter, drawn large.
    pub(crate) title: &'static str,
    /// The two lines under it: where, and when.
    pub(crate) lines: [&'static str; 2],
    /// Where the camera hangs, from the player's ship.
    pub(crate) camera: Meters3,
    pub(crate) talk: Vec<Line>,
    /// The shots that come on with a line of the talk, by the line's place in
    /// it.
    pub(crate) shots: Vec<(usize, EventActionConfig)>,
    /// The ship flies in while the scene plays, stops, and turns to this place.
    pub(crate) arrives_facing: Option<Meters3>,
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
/// The helm orders of a ship that arrives in its opening scene.
const ORDER_ARRIVE: &str = "arrive";
const ORDER_FACE: &str = "face_the_way";
/// How long an arriving ship is seen under way before it slows down.
const ARRIVAL_COAST_SECONDS: f64 = 2.5;
/// How close to its bearing an arriving ship settles.
const ARRIVAL_TOLERANCE_DEGREES: f32 = 2.0;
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
    /// a skip runs too. A `first` task that says nothing hands its tip to the
    /// last line, which then gives the goal too.
    fn scene(&self, first: &Beat) -> Vec<EventActionConfig> {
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
        if self.arrives_facing.is_some() {
            timeline.push((
                ARRIVAL_COAST_SECONDS,
                vec![EventActionConfig::StopShip(StopShipActionConfig {
                    order: ORDER_ARRIVE.to_string(),
                    ship: ID_TRAINER.to_string(),
                })],
            ));
        }
        for (line, (speaker, words)) in self.talk.iter().enumerate() {
            let shots = self.shots.iter().filter(|(on, _)| *on == line);
            let mut said: Vec<_> = shots.map(|(_, shot)| shot.clone()).collect();
            let words = if line + 1 == self.talk.len() && !first.speaks_first() {
                first.with_tip(words)
            } else {
                (*words).to_string()
            };
            said.push(said_by(speaker, &words, 0));
            timeline.push((at, said));
            at += line_secs(&words);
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
                anchor: ID_TRAINER.to_string(),
                offset: self.camera,
                frame: CameraOffsetFrame::World,
                look_at: CameraLookAtConfig::Object(ID_TRAINER.to_string()),
            }),
            cinematic(SCENE_OPENING, self.arrives_facing.is_none(), steps),
        ]
    }

    /// An arriving ship at rest turns to the way ahead.
    fn face_the_way(&self) -> Option<ScenarioEventConfig> {
        let look_at = self.arrives_facing?;
        Some(once(
            "arrived",
            EventConfig::OnShipOrderComplete,
            vec![
                EventFilterConfig::ShipOrder(ShipOrderFilterConfig {
                    order: Some(ORDER_ARRIVE.to_string()),
                    ..Default::default()
                }),
                in_beat(0.0),
            ],
            vec![EventActionConfig::ForceAlign(ForceAlignActionConfig {
                order: ORDER_FACE.to_string(),
                ship: ID_TRAINER.to_string(),
                look_at,
                tolerance_degrees: ARRIVAL_TOLERANCE_DEGREES,
            })],
        ))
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
            // The words on screen name the keys.
            keys: Some(vec![]),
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
        assert!(
            beats[0].lull.is_none(),
            "'{id}': the opening scene is the lull before the first task"
        );
        let opening_gives_goal = opening.talk.iter().any(|(_, words)| gives_goal(words));
        assert!(
            opening_gives_goal != beats[0].gives_goal(),
            "'{id}': the opening or the first task gives the first goal"
        );
        let first = begin(0, &beats[0], voice);
        // No task is live yet, and a lost ship must still count.
        stage.push(advance(0.0));
        stage.extend(opening.scene(&beats[0]));
        let mut events = vec![on_start(stage), Opening::over(first)];
        events.extend(opening.face_the_way());
        // Last task first. Handlers of one event run in this order and see what
        // an earlier one wrote, so the event that ends a task would otherwise
        // count for the next task too.
        for (index, beat) in beats.iter().enumerate().rev() {
            let goal = (0..=index)
                .rev()
                .find(|earlier| *earlier == 0 || beats[*earlier].gives_goal())
                .map(goal_id)
                .expect("the first task has a goal");
            let mut done = vec![EventActionConfig::EndTalk(EndTalkActionConfig)];
            done.extend(beat.closes.iter().cloned());
            match beats.get(index + 1) {
                Some(after) => {
                    if after.gives_goal() {
                        done.push(complete_objective(goal));
                    }
                    done.extend(lead_to(index + 1, after, voice));
                }
                None => done.extend(finish(&goal, won.0, won.1, next)),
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
                        beat.tip
                    )
                });
                filters.push(in_beat(number_of(index)));
                events.push(once(handler, event, filters, done));
            }
        }
        for (index, beat) in beats.iter().enumerate() {
            events.extend(speech(index, beat, voice));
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
