//! The scenario state a world save carries, and how a resumed load puts it
//! back.
//!
//! A saved world names the scenario it was running and what that scenario had
//! done: the clock, the mutable variables, the objectives on the HUD, the
//! story log and comms display, the HUD readouts, the keyed timers still running, the `once`
//! handlers already spent, the objective marks on generated bodies, every
//! sequence and cinematic at its step, the title card, the dock chips and
//! objective chips its beats hold up, whether a beat holds the player's helm
//! and which bodies stand in which areas. A Load inserts it as
//! [`ResumedScenario`]; the loader restores it before it fires `OnResume`
//! instead of `OnStart`.

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use bevy_rand::prelude::WyRand;
use nova_events::prelude::{GeneratedBodyId, HandlerRetired};
use nova_gameplay::prelude::{HandlerDesignId, SpentGlobalHandlers};
use nova_hud::prelude::{
    HintEmphasis, ObjectiveChipHolds, ObjectiveNotifications, RibbonTabLatch, SavedCommsDisplay,
};
use nova_ship::prelude::PlayerControlSuspended;

use crate::prelude::*;

/// Glob-import surface: `use nova_scenario::resume::prelude::*` brings the
/// saved scenario state and the resources around it into scope.
pub mod prelude {
    pub use super::{
        GlobalHandlerId, ResumedScenario, SavedAreaOccupant, SavedCinematic, SavedCinematicEnding,
        SavedCinematicTitle, SavedObjectiveChip, SavedScenario, SavedScreenEffect, SavedSequence,
        ScenarioHandlerId, SpentHandlers,
    };
}

/// The scenario state one world save carries.
///
/// A save on any frame keeps a running sequence or cinematic at the step it
/// stands on, with the seconds it has waited there, so a Load runs the rest of
/// the script from that step.
#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct SavedScenario {
    /// The scenario that was running. A Load loads this id, and refuses a
    /// save whose id the loaded content lacks.
    pub scenario_id: ScenarioId,
    /// The pause-frozen scenario clock, in seconds.
    pub elapsed: f64,
    /// Every mutable scenario variable. Watched variables are derived from
    /// the world and are not saved.
    pub variables: BTreeMap<String, VariableLiteral>,
    /// The objectives on the HUD, in posting order.
    pub objectives: Vec<ObjectiveActionConfig>,
    /// The completed objectives, in completion order. Absent in a v0.19.0
    /// save, which reads as none.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub completed_objectives: Vec<ObjectiveActionConfig>,
    /// The story log, in delivery order.
    pub story: Vec<StoryMessage>,
    /// The hint that stands. A save with none leaves the field out.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub hint: Option<String>,
    /// Which story entries the comms panel has consumed, queued or shown.
    pub comms: SavedCommsDisplay,
    /// The HUD readouts, in authored order.
    pub readouts: Vec<HudReadoutActionConfig>,
    /// Every running keyed timer and the seconds it had LEFT. A resumed load
    /// rebases each one on the restored clock.
    pub timers: BTreeMap<String, f64>,
    /// The `once` handlers of the scenario that fired, by their authored
    /// ids. A resumed load does not rebuild them, wherever they now stand in
    /// the scenario's `events`. An `OnResume` handler is never listed: it
    /// fires once per load. A Load refuses an id the scenario's `once`
    /// handlers lack.
    pub spent_handlers: Vec<HandlerDesignId>,
    /// The global `once` handlers that fired in this run, by their authored
    /// ids ([`SpentGlobalHandlers`]). A Load refuses an id that names no
    /// loaded global `once` handler.
    pub spent_global_handlers: Vec<HandlerDesignId>,
    /// The objective marks on generated bodies, by body id.
    pub marks: Vec<(GeneratedBodyId, String)>,
    /// Every sequence and cinematic run that holds its key, in start order:
    /// a live run, and one a step deadline stopped.
    pub sequences: Vec<SavedSequence>,
    /// The scene endings not announced yet. A Load announces them on its
    /// first frame.
    pub cinematic_endings: Vec<SavedCinematicEnding>,
    /// The title card on screen, with its age.
    pub cinematic_title: Option<SavedCinematicTitle>,
    /// The screen effect that plays, with its age. A save with none leaves the
    /// field out.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub screen_effect: Option<SavedScreenEffect>,
    /// The stream `PickOne` draws from. A scenario with no `PickOne` has none,
    /// and its save leaves the field out.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub pick_rng: Option<WyRand>,
    /// Whether a beat holds the player's helm (`SuspendControl`).
    pub control_suspended: bool,
    /// The dock chips a beat emphasizes, by verb, sorted.
    pub hint_emphasis: Vec<String>,
    /// Whether the player opened Tab in this world. While clear, the keybind
    /// ribbon pulses its INTERFACE chip.
    pub ribbon_tab_latch: bool,
    /// The objective chips a beat holds up, by objective id, sorted.
    pub chip_holds: Vec<String>,
    /// The objective chips on screen, oldest first, each with its pop,
    /// dwell and fade age.
    pub objective_chips: Vec<SavedObjectiveChip>,
    /// Every objective the chips posted, by id and text, in posting order.
    /// A Load posts none of them again.
    pub objectives_posted: Vec<(String, String)>,
    /// Every body inside an area, as the area tracker counts it. A Load
    /// counts each one inside again with no second `OnEnter`.
    pub areas: Vec<SavedAreaOccupant>,
    /// The scenario camera's shot; `None` in a run with no scenario camera.
    pub camera: Option<SavedCameraShot>,
}

/// One objective chip on screen in a save.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct SavedObjectiveChip {
    /// The objective the chip shows.
    pub id: String,
    /// The text the chip shows.
    pub message: String,
    /// Seconds since the chip posted.
    pub age_secs: f32,
    /// Seconds since the chip was read; `None` while it is unread.
    pub read_secs: Option<f32>,
}

/// One running [`SequenceActionConfig`] or [`CinematicActionConfig`] in a
/// save.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct SavedSequence {
    /// The authored key the run and its gates are filed under.
    pub key: String,
    /// The authored steps, as the run started them.
    pub steps: Vec<SequenceStepConfig>,
    /// The step waiting to run.
    pub step: usize,
    /// Scenario seconds the run has stood on `step`.
    pub waited: f64,
    /// Whether the step's `until` gate fired.
    pub gate_open: bool,
    /// Whether a step deadline stopped the run.
    pub stopped: bool,
    /// The scene part of a cinematic; `None` for a plain sequence.
    pub cinematic: Option<SavedCinematic>,
}

/// The scene part of a [`SavedSequence`].
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct SavedCinematic {
    /// Whether the skip binding may end the scene.
    pub skippable: bool,
    /// Scenario seconds since the scene started, for the skip hold-off.
    pub age: f64,
    /// Whether the scene reported its ending.
    pub ended: bool,
}

/// A scene ending waiting for its announcement.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct SavedCinematicEnding {
    /// The scene's authored key.
    pub key: String,
    /// Whether the player skipped the scene.
    pub skipped: bool,
}

/// The title card on screen.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct SavedCinematicTitle {
    /// The card as posted.
    pub config: CinematicTitleActionConfig,
    /// Scenario seconds since the card went up.
    pub age: f64,
}

/// The screen effect that plays.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct SavedScreenEffect {
    /// The effect as posted.
    pub config: ScreenEffectActionConfig,
    /// Scenario seconds since it started.
    pub age: f64,
}

/// One body the area tracker counts inside one area, both by id.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct SavedAreaOccupant {
    /// The area's [`EntityId`](nova_events::prelude::EntityId).
    pub area: String,
    /// The body's [`EntityId`](nova_events::prelude::EntityId).
    pub body: String,
}

impl SavedScenario {
    /// Capture what `scenario` has done so far, from the app `app`.
    ///
    /// # Panics
    ///
    /// When `app` has no [`NovaEventWorld`], [`SpentHandlers`],
    /// [`SpentGlobalHandlers`] or [`GeneratedMarks`]: a scenario run always
    /// has them. The HUD and helm resources are read when present; a rig
    /// without them holds none. The caller supplies the comms checkpoint from
    /// the same frame.
    pub fn capture(scenario: &ScenarioConfig, app: &World, comms: SavedCommsDisplay) -> Self {
        let world = app.resource::<NovaEventWorld>();
        let spent = app.resource::<SpentHandlers>();
        let spent_global = app.resource::<SpentGlobalHandlers>();
        let marks = app.resource::<GeneratedMarks>();
        let mut hint_emphasis: Vec<String> = app
            .get_resource::<HintEmphasis>()
            .map(|emphasis| emphasis.verbs().cloned().collect())
            .unwrap_or_default();
        hint_emphasis.sort();
        let mut chip_holds: Vec<String> = app
            .get_resource::<ObjectiveChipHolds>()
            .map(|holds| holds.ids().cloned().collect())
            .unwrap_or_default();
        chip_holds.sort();
        let notifications = app.get_resource::<ObjectiveNotifications>();
        let objective_chips = notifications
            .map(|notifications| {
                notifications
                    .saved_shown()
                    .into_iter()
                    .map(|(id, message, age_secs, read_secs)| SavedObjectiveChip {
                        id,
                        message,
                        age_secs,
                        read_secs,
                    })
                    .collect()
            })
            .unwrap_or_default();
        let objectives_posted = notifications
            .map(ObjectiveNotifications::saved_seen)
            .unwrap_or_default();
        Self {
            scenario_id: scenario.id.clone(),
            elapsed: world.scenario_elapsed(),
            variables: world
                .mutable_variables()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect(),
            objectives: world.objectives().to_vec(),
            completed_objectives: world.completed_objectives().to_vec(),
            story: world.story_messages().to_vec(),
            hint: world.hint().map(ToOwned::to_owned),
            comms,
            readouts: world.hud_readouts().to_vec(),
            timers: world.timers_remaining().collect(),
            spent_handlers: spent.0.iter().cloned().collect(),
            spent_global_handlers: spent_global.0.iter().cloned().collect(),
            marks: marks
                .iter()
                .map(|(id, label)| (id.clone(), label.clone()))
                .collect(),
            sequences: world.saved_sequences(),
            cinematic_endings: world.saved_cinematic_endings(),
            cinematic_title: world.saved_cinematic_title(),
            screen_effect: world.saved_screen_effect(),
            pick_rng: world.saved_pick_rng(),
            control_suspended: app
                .get_resource::<PlayerControlSuspended>()
                .is_some_and(|suspended| suspended.0),
            hint_emphasis,
            ribbon_tab_latch: app
                .get_resource::<RibbonTabLatch>()
                .is_some_and(|latch| latch.0),
            chip_holds,
            objective_chips,
            objectives_posted,
            areas: crate::objects::area::saved_area_occupants(app),
            camera: crate::loader::saved_camera_shot(app),
        }
    }
}

/// The saved scenario state a Load brought in, waiting for its scenario to
/// load. The loader takes it on the load whose id matches and restores it
/// before `OnResume` fires.
#[derive(Resource, Debug, Clone)]
pub struct ResumedScenario(pub SavedScenario);

/// The authored id of a scenario `once` handler, worn by its handler entity
/// so the retired handler can be named in the save. A repeating handler, an
/// `OnResume` handler and the engine's own gate handlers wear none.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct ScenarioHandlerId(pub HandlerDesignId);

/// Which `once` handlers of the loaded scenario have fired, by authored id.
/// Seeded from the save on a resumed load, so a handler skipped at the
/// rebuild is still listed on the next save. Cleared at teardown.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct SpentHandlers(pub BTreeSet<HandlerDesignId>);

/// The authored id of a dispatched global `once` handler, worn by its
/// handler entity so the retired handler is recorded in
/// [`SpentGlobalHandlers`].
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct GlobalHandlerId(pub HandlerDesignId);

/// Record a retired `once` handler: a scenario handler in [`SpentHandlers`],
/// a global one in [`SpentGlobalHandlers`]. Runs before the engine's despawn
/// applies, so the id is still on the entity.
pub(crate) fn record_spent_handler(
    retired: On<HandlerRetired>,
    handlers: Query<(Option<&ScenarioHandlerId>, Option<&GlobalHandlerId>)>,
    mut spent: ResMut<SpentHandlers>,
    mut spent_global: ResMut<SpentGlobalHandlers>,
) {
    let Ok((scenario, global)) = handlers.get(retired.handler) else {
        return;
    };
    if let Some(id) = scenario {
        spent.0.insert(id.0.clone());
    }
    if let Some(id) = global {
        spent_global.0.insert(id.0.clone());
    }
}

#[cfg(all(test, feature = "serde"))]
mod tests {
    use nova_events::prelude::SectorCoord;
    use rand::SeedableRng as _;

    use super::*;

    /// A saved scenario with every field set survives the RON the world save
    /// is written in: the typed body id, the literal variables and the timer
    /// remainders all read back as written.
    #[test]
    fn a_saved_scenario_round_trips_through_ron() {
        let saved = SavedScenario {
            scenario_id: "open_world".to_string(),
            elapsed: 61.5,
            variables: BTreeMap::from([
                ("count".to_string(), VariableLiteral::Number(3.0)),
                ("done".to_string(), VariableLiteral::Boolean(false)),
                ("tag".to_string(), VariableLiteral::String("a".to_string())),
            ]),
            objectives: vec![ObjectiveActionConfig::new("find", "Find the wreck")],
            completed_objectives: vec![ObjectiveActionConfig::new("undock", "Leave the port")],
            story: vec![
                StoryMessage {
                    hint: None,
                    speaker: "Control".to_string(),
                    text: "Go.".to_string(),
                    dwell: Some(4.0),
                    icon: None,
                    said_at: Some(16.25),
                },
                // A message of a save from before messages had a time.
                ron::from_str(r#"(speaker:"Control",text:"Wait.")"#).unwrap(),
            ],
            hint: Some("Press {key:autopilot_stop} to stop.".to_string()),
            comms: default(),
            readouts: vec![HudReadoutActionConfig::new("left", "count")],
            timers: BTreeMap::from([("patrol".to_string(), 12.25)]),
            spent_handlers: vec!["wake".into(), "debrief".into()],
            spent_global_handlers: vec!["test/first_trade".into()],
            marks: vec![(
                GeneratedBodyId::new(SectorCoord::new(-1, 0, 2), "background_rock", 4),
                "WRECK".to_string(),
            )],
            sequences: vec![SavedSequence {
                key: "briefing".to_string(),
                steps: vec![SequenceStepConfig {
                    after: Some(5.0),
                    ..default()
                }],
                step: 0,
                waited: 2.5,
                gate_open: false,
                stopped: false,
                cinematic: Some(SavedCinematic {
                    skippable: true,
                    age: 2.5,
                    ended: false,
                }),
            }],
            cinematic_endings: vec![SavedCinematicEnding {
                key: "intro".to_string(),
                skipped: true,
            }],
            cinematic_title: None,
            screen_effect: None,
            pick_rng: Some(WyRand::from_seed(7u64.to_ne_bytes())),
            control_suspended: true,
            hint_emphasis: vec!["STOP".to_string()],
            ribbon_tab_latch: true,
            chip_holds: vec!["dock".to_string()],
            objective_chips: vec![SavedObjectiveChip {
                id: "dock".to_string(),
                message: "Dock".to_string(),
                age_secs: 13.0,
                read_secs: Some(0.25),
            }],
            objectives_posted: vec![("dock".to_string(), "Dock".to_string())],
            areas: vec![SavedAreaOccupant {
                area: "ring".to_string(),
                body: "player".to_string(),
            }],
            camera: Some(SavedCameraShot {
                pose: None,
                anchor: Some(SavedCameraAnchor {
                    anchor: "player".to_string(),
                    offset: nova_events::prelude::Meters3::new(0.0, 20.0, 80.0),
                    frame: CameraOffsetFrame::Local,
                    look_at: SavedCameraLookAt::Object("station".to_string()),
                }),
                blend: Some(SavedCameraBlend {
                    from: Some(Transform::from_xyz(1.0, 2.0, 3.0)),
                    relative_from: None,
                    seconds: 2.0,
                    easing: CameraEasing::Smooth,
                    elapsed: 0.5,
                }),
                free_fly: false,
            }),
        };
        let text = ron::ser::to_string(&saved).unwrap();
        let back: SavedScenario = ron::from_str(&text).unwrap();
        assert_eq!(ron::ser::to_string(&back).unwrap(), text);
        assert_eq!(
            back.story
                .iter()
                .map(|said| said.said_at)
                .collect::<Vec<_>>(),
            [Some(16.25), None]
        );
    }
}
