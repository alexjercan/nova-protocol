//! The practice level of a lesson: one place, one skill, one instructor.
//!
//! A level is data. [`Practice`] holds what differs, and [`Practice::build`]
//! writes the handlers, so every level behaves the same way:
//!
//! - It opens on a short scene over the place. The player may skip it.
//! - Then it goes step by step. The instructor says a line, one task goes up,
//!   and the event that proves the skill takes it down.
//! - NOTHING IS CUT OFF. The next step waits until the player has read what the
//!   last one said, or passed it with the message key.
//! - The key row stays up for the whole level and shows the keys in
//!   [`Practice::keys`] and no other.
//! - It ends. The first ending whose condition holds says its line and wins
//!   the level. A lost ship starts the level again.
//!
//! A level declares [`ScenarioRole::Lesson`]: no picker lists it, and the only
//! way in is the Practice button of the lesson it belongs to.

use bevy::prelude::*;
use nova_events::prelude::*;
use nova_gameplay::prelude::*;
use nova_scenario::prelude::*;
use nova_ship::prelude::ShipCapabilities;

use super::{
    marks::Mark,
    pacing::read_secs,
    staging::stage::{area, base},
    tutorial::{
        range::{apply_portraits, ID_TRAINER},
        CHIEF_ADLER,
    },
    BaseContentAssets,
};
use crate::{
    base_content::{
        sections::{
            BASIC_CONTROLLER_SECTION_ID, LIGHT_HULL_SECTION_ID, REINFORCED_HULL_SECTION_ID,
        },
        ships,
    },
    scenario_helpers::prelude::*,
};

mod advanced_combat;
mod advanced_flight;
mod basic_flight;
mod combat;
mod hull;
mod inventory;
mod map_and_jobs;
mod mining;
mod open_world;
mod shipbuilding;

pub(crate) use advanced_combat::*;
pub(crate) use advanced_flight::*;
pub(crate) use basic_flight::*;
pub(crate) use combat::*;
pub(crate) use hull::*;
pub(crate) use inventory::*;
pub(crate) use map_and_jobs::*;
pub(crate) use mining::*;
pub(crate) use open_world::*;
pub(crate) use shipbuilding::*;

/// Every practice level, in generated-content order.
pub(crate) fn catalog(assets: &BaseContentAssets) -> Vec<ScenarioConfig> {
    let mut levels: Vec<ScenarioConfig> = basic_flight::levels(assets)
        .into_iter()
        .chain(advanced_flight::levels(assets))
        .chain(mining::levels(assets))
        .chain(combat::levels(assets))
        .chain(advanced_combat::levels(assets))
        .chain(shipbuilding::levels(assets))
        .chain(map_and_jobs::levels(assets))
        .chain(inventory::levels(assets))
        .chain(hull::levels(assets))
        .chain(open_world::levels())
        .map(|level| level.build(assets.cubemap.clone()))
        .collect();
    for level in &mut levels {
        level.music = practice_music(&level.id);
        // The rescue level takes the drives on purpose. A freighter carries no
        // gun, so the loss of its last drive neutralizes it.
        if level.id == PRACTICE_RESCUE_ID {
            level
                .events
                .retain(|event| event.name != EventConfig::OnNeutralized);
        }
    }
    levels
}

/// The music choices for the base practice lessons.
fn practice_music(id: &ScenarioId) -> Option<ScenarioMusicPolicy> {
    use MusicInCombatType::{Keep, Yield};

    let (track, in_combat) = match id.as_str() {
        PRACTICE_DUEL_ID | PRACTICE_COVER_ID | PRACTICE_PARTS_ID | PRACTICE_WARHEADS_ID => {
            (Some("base/the_hunter"), Keep)
        }
        PRACTICE_FIRE_ID
        | PRACTICE_NEUTRAL_ID
        | PRACTICE_RELOAD_ID
        | PRACTICE_DAMAGE_ID
        | PRACTICE_TORPEDO_ID
        | PRACTICE_HANDS_OFF_ID
        | PRACTICE_RAILGUN_ID => (Some("base/intense_electronic_action"), Keep),
        PRACTICE_LOCK_ID | PRACTICE_TURRETS_ID | PRACTICE_REPAIR_ID | PRACTICE_RESCUE_ID => {
            (Some("base/unseen"), Yield)
        }
        PRACTICE_RADAR_ID | PRACTICE_COLLAPSE_ID | PRACTICE_PEACE_ID => {
            (Some("base/unknown"), Yield)
        }
        PRACTICE_GOTO_ID
        | PRACTICE_CANCEL_ID
        | PRACTICE_HELM_ID
        | PRACTICE_TEST_FLIGHT_ID
        | PRACTICE_LONG_ID
        | PRACTICE_RESEARCH_ID => (Some("base/stellar_cruise"), Yield),
        PRACTICE_THRUSTERS_ID
        | PRACTICE_MATCH_ID
        | PRACTICE_VISIT_ID
        | PRACTICE_HIRE_ID
        | PRACTICE_ORDERS_ID
        | PRACTICE_PICKUP_ID => (Some("base/little_blue_speck"), Yield),
        PRACTICE_ORBIT_ID | PRACTICE_MAP_ID | PRACTICE_HEAVY_ID | PRACTICE_CUT_ID
        | PRACTICE_ORES_ID => (Some("base/uncharted"), Yield),
        PRACTICE_MARKET_ID | PRACTICE_DELIVERY_ID | PRACTICE_OWNER_ID | PRACTICE_PRODUCTION_ID => {
            (Some("base/ambient_soundtrack"), Yield)
        }
        PRACTICE_LOOT_ID | PRACTICE_STRIP_ID | PRACTICE_REFURBISH_ID => {
            (Some("base/hidden_nebula"), Yield)
        }
        PRACTICE_CAMERA_ID | PRACTICE_STOP_ID | PRACTICE_ROLL_ID | PRACTICE_RCS_ID
        | PRACTICE_DOCK_ID | PRACTICE_REBIND_ID | PRACTICE_REFIT_ID | PRACTICE_CRAFT_ID
        | PRACTICE_JETTISON_ID => (None, Yield),
        _ => return None,
    };
    Some(ScenarioMusicPolicy::Playlist {
        tracks: track.into_iter().map(Into::into).collect(),
        order: MusicPlaylistOrderType::Ordered,
        in_combat,
    })
}

/// Which step is live. Between a finished step and the next one it holds the
/// step's number and a half: the instructor still talks.
const VAR_STEP: &str = "step";
/// The step of a level that is won. A ship lost after that is no defeat.
const STEP_WON: f64 = 90.0;
/// The step of a level that is already lost, while the explosion plays out.
/// Greater than [`STEP_WON`] so neither the sibling destruction/neutralization
/// handler nor any victory/fail handler can race with the pending defeat.
const STEP_LOST: f64 = 95.0;
/// Beat after player ship destruction/neutralization before showing DEFEAT so
/// the player sees the explosion and breakup instead of an instant freeze.
const DEFEAT_EXPLOSION_DELAY_SECS: f64 = 1.8;
/// Beat after final target destruction in Combat / Advanced Combat lessons
/// before the closing line and VICTORY so the blast plays out first.
pub(crate) const VICTORY_EXPLOSION_DELAY_SECS: f64 = 1.8;
/// When the player last did NOT do what a held step asks.
const VAR_SINCE: &str = "since";

/// The key of the opening scene.
const SCENE: &str = "opening";
/// When the instructor starts to talk in the opening scene.
const SCENE_TALK_AT: f64 = 1.0;
/// How long one straight piece of a camera's circle takes. Short pieces of a
/// circle read as a circle.
const ORBIT_PIECE_SECS: f64 = 0.5;

/// Chips of the key row that no campaign emphasizes.
const HINT_INTERFACE: &str = "INTERFACE";
const HINT_LOOK: &str = "LOOK";
const HINT_DRIVE: &str = "DRIVE";
const HINT_ROLL: &str = "ROLL";
const HINT_CANCEL: &str = "CANCEL";
const HINT_HELM: &str = "HELM";
const HINT_MINE: &str = "MINE";
const HINT_FREE_LOOK: &str = "FREE LOOK";
const HINT_AIM: &str = "AIM";
const HINT_FIRE: &str = "FIRE";
const HINT_TORPEDO: &str = "TORPEDO";
const HINT_RAILGUN: &str = "RAILGUN";

/// The light of a level: a high sun, a low sun, and a far cold one.
const NOON: Srgba = Srgba::new(1.0, 0.96, 0.90, 1.0);
const DUSK: Srgba = Srgba::new(1.0, 0.72, 0.46, 1.0);
const COLD: Srgba = Srgba::new(0.74, 0.88, 1.0, 1.0);

/// The entity id of the training station in the levels that have one.
const STATION: &str = "station";

const fn at(x: f32, y: f32, z: f32) -> Meters3 {
    Meters3::new(x, y, z)
}

/// The verbs a level's ship has. Everything else is refused, so a key that the
/// lesson does not teach does nothing.
pub(crate) const NO_VERBS: ShipCapabilities = ShipCapabilities {
    stop_enabled: false,
    goto_enabled: false,
    orbit_enabled: false,
    lock_enabled: false,
    rcs_enabled: false,
    point_defense_enabled: false,
    dock_enabled: false,
};

/// The helm of the combat levels: brakes, fine flight and locks. Point defense
/// stays off, so nothing shoots that the player did not ask to.
pub(crate) const GUNNER: ShipCapabilities = ShipCapabilities {
    stop_enabled: true,
    rcs_enabled: true,
    lock_enabled: true,
    ..NO_VERBS
};

/// Whether the ship is inside the gate that the live step wants it to stop in.
const VAR_PARKED: &str = "parked";

/// The filters of a STOP that ended inside the gate of the live step.
fn parked() -> [EventFilterConfig; 2] {
    [entity(ID_TRAINER), number_equals(VAR_PARKED, 1.0)]
}

/// The handlers that keep [`VAR_PARKED`] true to `gate`.
fn parking(gate: &str) -> [ScenarioEventConfig; 2] {
    [(EventConfig::OnEnter, 1.0), (EventConfig::OnExit, 0.0)].map(|(event, inside)| {
        always(
            event,
            vec![entity_pair(gate, ID_TRAINER)],
            vec![set_number(VAR_PARKED, inside)],
        )
    })
}

/// One thing that can happen: an event, and the filters that say which one.
pub(crate) type Way = (EventConfig, Vec<EventFilterConfig>);

/// A condition in the short form the editor shows, for example `speed > 40`.
pub(crate) fn when(condition: &str) -> EventFilterConfig {
    EventFilterConfig::Expression(ExpressionFilterConfig(
        condition
            .parse()
            .unwrap_or_else(|error| panic!("'{condition}' is no condition: {error}")),
    ))
}

/// A watch on one property of the player's ship.
pub(crate) fn watch(variable: &str, property: EntityProperty) -> WatchConfig {
    watch_on(variable, ID_TRAINER, property)
}

/// A watch on one property of the body `id`.
pub(crate) fn watch_on(variable: &str, id: &str, property: EntityProperty) -> WatchConfig {
    WatchConfig {
        variable: variable.to_string(),
        query: QueryConfig::Entity(EntityQuery {
            filter: EntityQueryFilter { id: id.to_string() },
            property,
        }),
    }
}

/// How the opening scene is shot.
pub(crate) enum Shot {
    /// The camera circles `around` once in part: from `from` degrees over
    /// `sweep` more, `radius` meters out and `height` meters up.
    Orbit {
        around: &'static str,
        radius: f32,
        height: f32,
        from: f32,
        sweep: f32,
    },
}

impl Shot {
    /// Where the camera hangs, `share` of the way through the scene.
    fn pose(&self, share: f32) -> SetCameraAnchorActionConfig {
        let Self::Orbit {
            around,
            radius,
            height,
            from,
            sweep,
        } = self;
        let angle = (from + sweep * share).to_radians();
        SetCameraAnchorActionConfig {
            blend: None,
            anchor: (*around).to_string(),
            offset: Meters3::new(radius * angle.sin(), *height, radius * angle.cos()),
            frame: CameraOffsetFrame::World,
            look_at: CameraLookAtConfig::Object((*around).to_string()),
        }
    }
}

/// The scene a level opens with: a shot of the place, and what is said over
/// it.
pub(crate) struct Opening {
    pub(crate) shot: Shot,
    pub(crate) says: Vec<&'static str>,
    /// What else happens in the scene, and the second it happens. The player
    /// cannot skip a scene that has any: a skip would lose it.
    pub(crate) during: Vec<(f64, EventActionConfig)>,
}

impl Opening {
    /// The scene itself. What it leaves behind is in [`Opening::over`], which
    /// a skip runs too.
    fn scene(&self) -> Vec<EventActionConfig> {
        let talk: f64 = self.says.iter().map(|line| read_secs(line)).sum();
        let pieces = ((SCENE_TALK_AT + talk) / ORBIT_PIECE_SECS).ceil() as u32;
        // Camera pieces and lines on one clock: a scene has one chain of steps.
        let mut beats: Vec<(f64, EventActionConfig)> = (0..pieces)
            .map(|piece| {
                let share = (piece + 1) as f32 / pieces as f32;
                let pose = SetCameraAnchorActionConfig {
                    blend: Some(CameraBlendConfig {
                        seconds: ORBIT_PIECE_SECS as f32,
                        easing: CameraEasing::Linear,
                    }),
                    ..self.shot.pose(share)
                };
                (
                    f64::from(piece) * ORBIT_PIECE_SECS,
                    EventActionConfig::SetCameraAnchor(pose),
                )
            })
            .collect();
        let mut at = SCENE_TALK_AT;
        for line in &self.says {
            beats.push((at, comms(CHIEF_ADLER, *line)));
            at += read_secs(line);
        }
        beats.extend(self.during.iter().cloned());
        beats.sort_by(|a, b| a.0.total_cmp(&b.0));

        let mut steps = Vec::new();
        let mut now = 0.0;
        for (at, action) in beats {
            steps.push(step(((at - now) * 100.0).round() / 100.0, vec![action]));
            now = at;
        }
        // The last piece of the circle still has to be flown.
        steps.push(step(ORBIT_PIECE_SECS, vec![]));
        vec![
            EventActionConfig::SuspendPlayerControl(SuspendPlayerControlActionConfig),
            EventActionConfig::SetCameraAnchor(self.shot.pose(0.0)),
            cinematic(SCENE, self.during.is_empty(), steps),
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
            vec![scene(SCENE)],
            actions,
        )
    }
}

/// One step of a level: a line, a task, and what proves it.
pub(crate) struct Step {
    /// The board's one line.
    task: String,
    says: Vec<&'static str>,
    /// What the instructor says when the task is done, before the next step.
    then: Vec<&'static str>,
    hints: Vec<&'static str>,
    opens: Vec<EventActionConfig>,
    closes: Vec<EventActionConfig>,
    /// Every way to do the task. With several, each one counts towards
    /// [`Step::times`].
    done: Vec<Way>,
    early_outcome: Option<Way>,
    /// The condition that must hold without a break until the step is done.
    hold: Option<EventFilterConfig>,
    times: u32,
}

impl Step {
    pub(crate) fn new(task: impl Into<String>) -> Self {
        Self {
            task: task.into(),
            says: Vec::new(),
            then: Vec::new(),
            hints: Vec::new(),
            opens: Vec::new(),
            closes: Vec::new(),
            done: Vec::new(),
            early_outcome: None,
            hold: None,
            times: 1,
        }
    }

    /// Said when the task goes up. A quick player is done before a second
    /// line, so a step says one line here and the rest in [`Step::then`].
    pub(crate) fn say(mut self, words: &'static str) -> Self {
        self.says.push(words);
        self
    }

    /// Said when the task is done.
    pub(crate) fn then(mut self, words: &'static str) -> Self {
        self.then.push(words);
        self
    }

    /// The chip of the key row that pulses while the task is up.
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

    /// Point the HUD at the body `id`, which stands in the level already, and
    /// put a gate of `radius` meters on its place. The ship that flies into
    /// the gate does the task.
    pub(crate) fn arrive(self, id: &str, label: &str, place: Meters3, radius: f32) -> Self {
        let gate = format!("{id}_gate");
        self.at(id, label)
            .open([area(&gate, place, radius)])
            .close([despawn_object(gate.clone())])
            .on(EventConfig::OnEnter, [entity_pair(gate, ID_TRAINER)])
    }

    /// Raise `mark` and its gate; the ship that flies into it does the task.
    pub(crate) fn reach(self, mark: &Mark) -> Self {
        let entered = mark.entered_by(ID_TRAINER);
        self.open(mark.raise())
            .open([mark.raise_gate()])
            .close(mark.clear())
            .on(EventConfig::OnEnter, [entered])
    }

    /// Raise `mark` and its gate; the ship that STOPs inside it does the task.
    /// The level needs the [`parking`] handlers of the mark's gate.
    pub(crate) fn stop_in(self, mark: &Mark) -> Self {
        self.open(mark.raise())
            .open([set_number(VAR_PARKED, 0.0), mark.raise_gate()])
            .close(mark.clear())
            .on(EventConfig::OnStopComplete, parked())
    }

    /// Raise `mark` and its gate; the ship that is all the way out of it again
    /// does the task. A gate in a gap asks for this: its entry fires on the
    /// nose, while the wings are still between the walls.
    pub(crate) fn pass(self, mark: &Mark) -> Self {
        let left = mark.entered_by(ID_TRAINER);
        self.open(mark.raise())
            .open([mark.raise_gate()])
            .close(mark.clear())
            .on(EventConfig::OnExit, [left])
    }

    /// An event that proves the task. A step with several counts all of them.
    pub(crate) fn on(
        mut self,
        event: EventConfig,
        filters: impl IntoIterator<Item = EventFilterConfig>,
    ) -> Self {
        self.done.push((event, filters.into_iter().collect()));
        self
    }

    /// Remember a terminal event for a target that must exist before this task.
    pub(crate) fn remember_outcome(mut self, event: EventConfig, target: &str) -> Self {
        self.early_outcome = Some((event, vec![entity(target)]));
        self
    }

    /// Done as soon as `condition` holds.
    pub(crate) fn once_true(self, condition: &str) -> Self {
        self.on(EventConfig::OnUpdate, [when(condition)])
    }

    /// Done when `condition` held for `seconds` without a break.
    pub(crate) fn held(mut self, seconds: f64, condition: &str) -> Self {
        self.hold = Some(when(condition));
        self.on(
            EventConfig::OnUpdate,
            [
                when(condition),
                when(&format!("scenario.elapsed - {VAR_SINCE} > {seconds}")),
            ],
        )
    }

    /// Whether the proofs are counted before the task is done.
    fn counts(&self) -> bool {
        self.times > 1 || self.done.len() > 1
    }

    /// Ask for the event this many times.
    pub(crate) fn times(mut self, times: u32) -> Self {
        self.times = times;
        self
    }
}

/// One way a level can end. The first one whose condition holds is taken.
pub(crate) struct Ending {
    pub(crate) when: Vec<EventFilterConfig>,
    pub(crate) line: Option<&'static str>,
    pub(crate) delay: Option<f64>,
}

impl Ending {
    /// The one ending of a level that has only one.
    pub(crate) fn plain(line: Option<&'static str>) -> Vec<Self> {
        vec![Self {
            when: vec![],
            line,
            delay: None,
        }]
    }

    /// One ending that waits `delay` seconds before saying its line and
    /// declaring Victory, so a final explosion can play out first.
    pub(crate) fn after(delay: f64, line: Option<&'static str>) -> Vec<Self> {
        vec![Self {
            when: vec![],
            line,
            delay: Some(delay),
        }]
    }
}

/// One practice level, before its handlers are written.
pub(crate) struct Practice {
    pub(crate) id: &'static str,
    pub(crate) name: &'static str,
    /// The one line under the name in the pause menu.
    pub(crate) description: &'static str,
    /// The DEFEAT banner of a lost ship.
    pub(crate) lost: &'static str,
    /// The VICTORY banner.
    pub(crate) won: &'static str,
    pub(crate) world: ScenarioWorldType,
    /// The chips of the key row, and no other.
    pub(crate) keys: &'static [&'static str],
    pub(crate) watches: Vec<WatchConfig>,
    /// Everything that stands in the level when it starts.
    pub(crate) stage: Vec<EventActionConfig>,
    pub(crate) opening: Opening,
    pub(crate) steps: Vec<Step>,
    /// Handlers beside the steps.
    pub(crate) asides: Vec<ScenarioEventConfig>,
    /// What loses the level besides a lost ship: the handler, what happened,
    /// and the DEFEAT banner.
    pub(crate) fails: Vec<(&'static str, Way, &'static str)>,
    pub(crate) endings: Vec<Ending>,
}

/// The number of a step as the scenario variable holds it, from one.
fn number_of(index: usize) -> f64 {
    index as f64 + 1.0
}

fn advance(step: f64) -> EventActionConfig {
    set_variable(VAR_STEP, number(step))
}

fn in_step(step: f64) -> EventFilterConfig {
    number_equals(VAR_STEP, step)
}

/// A handler that fires once.
pub(crate) fn once(
    id: impl Into<HandlerDesignId>,
    event: EventConfig,
    filters: Vec<EventFilterConfig>,
    actions: Vec<EventActionConfig>,
) -> ScenarioEventConfig {
    ScenarioEventConfig {
        label: None,
        position: None,
        name: event,
        once: Some(id.into()),
        filters,
        actions,
    }
}

/// A handler that fires every time.
pub(crate) fn always(
    event: EventConfig,
    filters: Vec<EventFilterConfig>,
    actions: Vec<EventActionConfig>,
) -> ScenarioEventConfig {
    ScenarioEventConfig {
        label: None,
        position: None,
        name: event,
        once: None,
        filters,
        actions,
    }
}

/// A line said once if `way` happens while step `number` is live.
fn nudge(id: &'static str, number: u32, way: Way, words: &'static str) -> ScenarioEventConfig {
    let (event, mut filters) = way;
    filters.push(in_step(f64::from(number)));
    once(id, event, filters, vec![comms(CHIEF_ADLER, words)])
}

fn objective(index: usize) -> String {
    format!("task_{}", index + 1)
}

/// The variable a step asked several times counts in.
fn tally(index: usize) -> String {
    format!("task_{}_count", index + 1)
}

/// Everything that goes up when step `index` starts.
fn begin(index: usize, step: &Step) -> Vec<EventActionConfig> {
    let mut actions = vec![advance(number_of(index))];
    if step.counts() {
        actions.push(set_number(tally(index), 0.0));
    }
    if step.hold.is_some() {
        actions.push(since_now());
    }
    actions.extend(step.opens.iter().cloned());
    actions.push(post_objective(objective(index), step.task.clone()));
    actions.extend(step.hints.iter().map(|verb| show_hint_emphasis(*verb)));
    actions.extend(step.says.iter().map(|line| comms(CHIEF_ADLER, *line)));
    actions
}

fn since_now() -> EventActionConfig {
    set_variable(
        VAR_SINCE,
        "scenario.elapsed".parse().expect("the clock parses"),
    )
}

impl Practice {
    fn build(self, cubemap: AssetRef<Image>) -> ScenarioConfig {
        let Self {
            id,
            name,
            description,
            lost,
            won,
            world,
            keys,
            watches,
            mut stage,
            opening,
            steps,
            asides,
            fails,
            endings,
        } = self;
        // No step is live in the scene, and a lost ship must still count.
        stage.push(advance(0.0));
        for (index, step) in steps.iter().enumerate() {
            if step.early_outcome.is_some() {
                stage.push(set_number(format!("task_{}_outcome", index + 1), 0.0));
            }
        }
        stage.extend(opening.scene());
        let mut events = vec![
            always(EventConfig::OnStart, vec![], stage),
            Opening::over(begin(0, &steps[0])),
        ];

        // Last step first. Handlers of one event run in this order and see
        // what an earlier one wrote, so a condition that ends a step would
        // otherwise end the next one in the same frame.
        for (index, step) in steps.iter().enumerate().rev() {
            let live = number_of(index);
            let after = live + 0.5;
            let silent = || vec![in_step(after), when("scenario.talking == false")];

            match steps.get(index + 1) {
                Some(next) => events.push(once(
                    format!("task_{}_starts", index + 2),
                    EventConfig::OnUpdate,
                    silent(),
                    begin(index + 1, next),
                )),
                None => {
                    for (nth, ending) in endings.iter().enumerate() {
                        let mut filters = silent();
                        filters.extend(ending.when.iter().cloned());
                        let mut outcome_actions = Vec::new();
                        outcome_actions.extend(ending.line.map(|line| comms(CHIEF_ADLER, line)));
                        // The banner waits by itself until the line is read.
                        outcome_actions.push(EventActionConfig::Outcome(OutcomeActionConfig::new(
                            ScenarioOutcomeKind::Victory,
                            won,
                        )));
                        let mut actions = vec![advance(STEP_WON)];
                        if let Some(delay) = ending.delay {
                            actions.push(EventActionConfig::Sequence(SequenceActionConfig {
                                key: format!("ending_{}", nth + 1),
                                steps: vec![SequenceStepConfig {
                                    after: Some(delay),
                                    actions: outcome_actions,
                                    ..Default::default()
                                }],
                            }));
                        } else {
                            actions.extend(outcome_actions);
                        }
                        events.push(once(
                            format!("ending_{}", nth + 1),
                            EventConfig::OnUpdate,
                            filters,
                            actions,
                        ));
                    }
                }
            }

            let mut done: Vec<EventActionConfig> = vec![advance(after)];
            done.extend(step.hints.iter().map(|verb| clear_hint_emphasis(*verb)));
            done.extend(step.closes.iter().cloned());
            done.push(complete_objective(objective(index)));
            done.extend(step.then.iter().map(|line| comms(CHIEF_ADLER, *line)));

            let handler = format!("task_{}_done", index + 1);
            if let Some((event, filters)) = &step.early_outcome {
                assert!(
                    step.done.is_empty() && !step.counts(),
                    "'{id}' task '{}' must have exactly one proof to remember it early",
                    step.task,
                );
                let outcome = format!("task_{}_outcome", index + 1);
                events.push(once(
                    handler,
                    EventConfig::OnUpdate,
                    vec![in_step(live), number_equals(outcome.clone(), 1.0)],
                    done,
                ));
                events.push(always(
                    event.clone(),
                    filters.clone(),
                    vec![set_number(outcome, 1.0)],
                ));
                continue;
            }

            assert!(
                !step.done.is_empty(),
                "'{id}' asks '{}' and nothing proves it",
                step.task
            );
            let proofs = step.done.iter().cloned().map(|(event, mut filters)| {
                filters.push(in_step(live));
                (event, filters)
            });
            if step.counts() {
                events.push(once(
                    handler,
                    EventConfig::OnUpdate,
                    vec![
                        in_step(live),
                        number_greater_than(tally(index), f64::from(step.times) - 0.5),
                    ],
                    done,
                ));
                events.extend(proofs.map(|(event, filters)| {
                    always(event, filters, vec![increment_variable(tally(index))])
                }));
            } else {
                events.extend(
                    proofs.map(|(event, filters)| {
                        once(handler.clone(), event, filters, done.clone())
                    }),
                );
            }
            if let Some(held) = &step.hold {
                events.push(always(
                    EventConfig::OnUpdate,
                    vec![
                        in_step(live),
                        EventFilterConfig::Conditional(ConditionalFilterConfig::not(held.clone())),
                    ],
                    vec![since_now()],
                ));
            }
        }
        events.extend(asides);
        let ship = |handler, event| (handler, (event, vec![entity(ID_TRAINER)]), lost, true);
        let custom_fails = fails
            .into_iter()
            .map(|(handler, way, banner)| (handler, way, banner, false));
        for (handler, (event, mut filters), banner, delay_explosion) in [
            ship("ship_destroyed", EventConfig::OnDestroyed),
            ship("ship_neutralized", EventConfig::OnNeutralized),
        ]
        .into_iter()
        .chain(custom_fails)
        {
            filters.push(number_less_than(VAR_STEP, STEP_WON));
            let defeat_actions = vec![
                EventActionConfig::Outcome(OutcomeActionConfig::new(
                    ScenarioOutcomeKind::Defeat,
                    banner,
                )),
                EventActionConfig::NextScenario(NextScenarioActionConfig {
                    scenario_id: id.to_string(),
                    linger: true,
                    delay: None,
                }),
            ];
            let mut actions = vec![advance(STEP_LOST)];
            if delay_explosion {
                actions.push(EventActionConfig::Sequence(SequenceActionConfig {
                    key: handler.to_string(),
                    steps: vec![SequenceStepConfig {
                        after: Some(DEFEAT_EXPLOSION_DELAY_SECS),
                        actions: defeat_actions,
                        ..Default::default()
                    }],
                }));
            } else {
                actions.extend(defeat_actions);
            }
            events.push(once(handler, event, filters, actions));
        }
        apply_portraits(&mut events);
        ScenarioConfig {
            description: description.to_string(),
            role: ScenarioRole::Lesson,
            keys: Some(keys.iter().map(|key| (*key).to_string()).collect()),
            watches,
            events,
            ..ScenarioConfig::new(id, name, cubemap, world)
        }
    }
}

/// The training station: a tower with four arms, about 150 m across. Nobody
/// sells or repairs anything here; it is a place to start from and to come
/// back to.
pub(crate) fn training_station(id: &str, name: &str, position: Meters3) -> EventActionConfig {
    const ARM: i32 = 7;
    const TOWER: i32 = 4;
    let mut cells: Vec<(IVec3, &str)> = Vec::new();
    for y in -TOWER..=TOWER {
        for (x, z) in [(0, 0), (1, 0), (0, 1), (-1, 0), (0, -1)] {
            cells.push((IVec3::new(x, y, z), REINFORCED_HULL_SECTION_ID));
        }
    }
    for reach in 2..=ARM {
        for way in [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z] {
            cells.push((way * reach, LIGHT_HULL_SECTION_ID));
        }
    }
    for way in [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z] {
        for y in [-1, 1] {
            cells.push((way * ARM + IVec3::Y * y, LIGHT_HULL_SECTION_ID));
        }
    }
    let sections = cells
        .into_iter()
        .map(|(cell, plate)| {
            let heart = cell == IVec3::ZERO;
            SpaceshipSectionConfig {
                id: format!("cell_{}_{}_{}", cell.x, cell.y, cell.z),
                position: cell.as_vec3(),
                rotation: Quat::IDENTITY,
                source: SectionSource::prototype(if heart {
                    BASIC_CONTROLLER_SECTION_ID
                } else {
                    plate
                }),
            }
        })
        .collect();
    spawn_object(ScenarioObjectConfig {
        base: base(id, name, position, Quat::IDENTITY),
        kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
            allegiance: Some(Allegiance::Neutral),
            controller: SpaceshipController::None,
            design: ships::inline_design(sections),
            look: ships::look(ships::LIGHT_FREIGHTER_SHIP_ID),
            inventory: ShipInventoryStock::new([]),
            ..Default::default()
        }),
    })
}
