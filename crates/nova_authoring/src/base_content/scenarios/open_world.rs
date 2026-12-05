//! The New Game harness: the scenario New Game loads onto the generated world.
//!
//! The scenario spawns the player's ship as the start role picked on the New
//! Game screen, and the lights. It declares `world: Generated((seed: None))`,
//! so it takes the seed and the role the player picked and the Scenarios
//! picker renders no row for it. `nova_world_base` sees the world block and
//! the one player ship and streams the seeded sectors in around it.
//!
//! The player starts docked at the session's starting station, the allied
//! station nearest the seed's origin, which `SpawnStartRole` reads from the
//! session. A fresh world posts one objective, [`TAKE_A_JOB_OBJECTIVE`], and
//! holds its chip, so the HUD shows the interface key beside the step until
//! the player's first interface open completes it. It is a cue, not a gate:
//! nothing waits on it. A Load restores it through the saved scenario state,
//! so only `OnStart` posts it, and a save taken after the open carries
//! neither the objective nor its spent `once` handler. A Load restores the
//! hold with the objective; `OnResume` sets it again, a no-op on a held chip
//! and on a Load after the open, where there is nothing to hold.
//! Station control speaks three times, once each per world: when the first
//! job's work is done it sends the player back to the poster, when the first
//! hand-in's [`FIRST_DELIVERY_BONUS_CR`] lands on the hull that handed it in
//! it says so, and when the world takes a held job it calls the contract
//! void. A procurement has no work in the world, so the hand-in line does
//! not wait on the first one.
//! The jobs the player takes and the start role's goal are the open
//! world's aims, and neither runs on scenario objectives. The one outcome is
//! the player's death, a Defeat with nothing queued: the menu offers Load last
//! save in a saved world and Main Menu everywhere.

use nova_events::prelude::Meters3;
use nova_scenario::prelude::*;
use nova_world_base::prelude::OPEN_WORLD_SCENARIO_ID;

use crate::{base_content::assets::BaseContentAssets, scenario_helpers::prelude::comms};

/// The id `SpawnStartRole` gives the ship the player starts in. A Switch
/// moves the control to other hulls and leaves this id on the start ship.
const PLAYER_ID: &str = "player";

/// A filter that passes a balance a scenario action moved:
/// `event.cause == "Scenario"`. The first-delivery bonus is this scenario's
/// one `GrantCredits`, so the filter passes only a bonus that was paid.
fn bonus_paid() -> EventFilterConfig {
    let text = |factor| VariableExpressionNode::new_term(VariableTermNode::new_factor(factor));
    EventFilterConfig::Expression(ExpressionFilterConfig(VariableConditionNode::new_equals(
        text(VariableFactorNode::new_event_field("cause")),
        text(VariableFactorNode::new_literal(VariableLiteral::String(
            "Scenario".to_string(),
        ))),
    )))
}

/// The first-step cue a fresh world posts, by the id its completion names.
/// The first interface open completes it.
const TAKE_A_JOB_OBJECTIVE: &str = "take_a_job";

/// Who speaks the job lines: the station side of the comms channel.
const STATION_CONTROL: &str = "Station Control";

/// What the first hand-in of a world pays over the job's reward, in credits.
const FIRST_DELIVERY_BONUS_CR: i32 = 50;

/// A filter that passes a job the world took: `event.cause == "Lost"`.
fn job_lost() -> EventFilterConfig {
    let text = |factor| VariableExpressionNode::new_term(VariableTermNode::new_factor(factor));
    EventFilterConfig::Expression(ExpressionFilterConfig(VariableConditionNode::new_equals(
        text(VariableFactorNode::new_event_field("cause")),
        text(VariableFactorNode::new_literal(VariableLiteral::String(
            "Lost".to_string(),
        ))),
    )))
}

/// A filter that passes the loss of the hull the player controlled:
/// `event.controlled == true`. A Switch moves the control and keeps every id,
/// so the hull is never named by id.
fn controlled_hull() -> EventFilterConfig {
    EventFilterConfig::Expression(ExpressionFilterConfig(VariableConditionNode::new_equals(
        VariableExpressionNode::new_term(VariableTermNode::new_factor(
            VariableFactorNode::new_event_field("controlled"),
        )),
        VariableExpressionNode::new_term(VariableTermNode::new_factor(
            VariableFactorNode::new_literal(VariableLiteral::Boolean(true)),
        )),
    )))
}

/// The open-world bootstrap scenario.
pub(crate) fn open_world(assets: &BaseContentAssets) -> ScenarioConfig {
    let mut start = vec![EventActionConfig::SpawnStartRole(StartRoleSpawnConfig {
        id: PLAYER_ID.to_string(),
    })];
    // Directional: the rig lights the whole world, wherever the start is.
    start.extend(ThreePointRig::around(OPEN_WORLD_SCENARIO_ID, Meters3::ZERO, 25.0).actions());
    let hold = EventActionConfig::ObjectiveChipHold(ObjectiveChipHoldActionConfig {
        id: TAKE_A_JOB_OBJECTIVE.to_string(),
    });
    // The objective first: a hold takes effect only on an active objective.
    let mut fresh_start = start.clone();
    fresh_start.push(EventActionConfig::Objective(ObjectiveActionConfig::new(
        TAKE_A_JOB_OBJECTIVE,
        "Take a job",
    )));
    fresh_start.push(hold.clone());
    start.push(hold);

    ScenarioConfig {
        description: "An open world generated from your seed: sparse asteroid clusters, \
                      planetoids and generated ships, streamed in around your ship as you fly."
            .to_string(),
        events: vec![
            // One spawn list for both openings: a fresh start and a resumed
            // load put the same ship and the same lights in the world, and
            // the save's ship state lands on the ship once it stands.
            ScenarioEventConfig {
                label: None,
                position: None,
                name: EventConfig::OnStart,
                once: true,
                filters: vec![],
                actions: fresh_start,
            },
            ScenarioEventConfig {
                label: None,
                position: None,
                name: EventConfig::OnResume,
                once: true,
                filters: vec![],
                actions: start,
            },
            ScenarioEventConfig {
                label: None,
                position: None,
                name: EventConfig::OnDestroyed,
                once: true,
                filters: vec![controlled_hull()],
                actions: vec![EventActionConfig::Outcome(OutcomeActionConfig::new(
                    ScenarioOutcomeKind::Defeat,
                    "Your ship was destroyed.",
                ))],
            },
            // From here on the list only grows at its end: a save names its
            // spent `once` handlers by index, so a handler added before any
            // of these would move them.
            // The first interface open, the key the held chip shows.
            ScenarioEventConfig {
                label: None,
                position: None,
                name: EventConfig::OnInterfaceOpened,
                once: true,
                filters: vec![],
                actions: vec![EventActionConfig::ObjectiveComplete(
                    ObjectiveCompleteActionConfig {
                        id: TAKE_A_JOB_OBJECTIVE.to_string(),
                    },
                )],
            },
            ScenarioEventConfig {
                label: None,
                position: None,
                name: EventConfig::OnJobDone,
                once: true,
                filters: vec![],
                actions: vec![comms(
                    STATION_CONTROL,
                    "Work confirmed. Return to the station that posted the job and hand it in.",
                )],
            },
            ScenarioEventConfig {
                label: None,
                position: None,
                name: EventConfig::OnJobHandedIn,
                once: true,
                filters: vec![],
                // The hull that handed the job in, even if the player
                // switches away before the grant runs.
                actions: vec![EventActionConfig::GrantCredits(GrantCreditsActionConfig {
                    ship: PAYLOAD_OTHER_REFERENCE.to_string(),
                    amount: FIRST_DELIVERY_BONUS_CR,
                })],
            },
            ScenarioEventConfig {
                label: None,
                position: None,
                name: EventConfig::OnJobDropped,
                once: true,
                filters: vec![job_lost()],
                actions: vec![comms(
                    STATION_CONTROL,
                    "Contract void. The target of the job is lost. The board has other work.",
                )],
            },
            // Last, so the handlers above keep the indexes a save names. A
            // refused bonus moves no credits and posts no line.
            ScenarioEventConfig {
                label: None,
                position: None,
                name: EventConfig::OnCreditsChanged,
                once: true,
                filters: vec![bonus_paid()],
                actions: vec![comms(
                    STATION_CONTROL,
                    format!(
                        "First delivery logged. A {FIRST_DELIVERY_BONUS_CR} cr bonus is on your \
                         account. The board has more work."
                    ),
                )],
            },
        ],
        ..ScenarioConfig::new(
            OPEN_WORLD_SCENARIO_ID,
            "Open World",
            assets.cubemap.clone(),
            ScenarioWorldType::Generated(GeneratedWorldConfig {
                seed: None,
                bounds: None,
                extent: WorldExtentType::Unbounded,
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use core::time::Duration;

    use bevy::{prelude::*, state::app::StatesPlugin, time::TimeUpdateStrategy};
    use nova_events::prelude::GameEventsPlugin;
    use nova_gameplay::{prelude::GameObjectives, PauseStates};
    use nova_hud::prelude::{ObjectiveNotifications, ObjectiveStackPlugin, OBJECTIVE_DWELL_SECS};
    use nova_scenario::test_support::{
        open_scenario_run, record_spent_handlers, register_interface_opened, settle_spawns,
    };
    use nova_ui::theme::ActiveUiTheme;

    use super::*;

    /// The open world with only its objective actions: the start role, the
    /// lights, the comms and the credits need a generated world this rig has
    /// not got. The handler list keeps its indexes, which the save names.
    fn objective_handlers() -> ScenarioConfig {
        let mut scenario = open_world(&BaseContentAssets::from_paths());
        for event in &mut scenario.events {
            event.actions.retain(|action| {
                matches!(
                    action,
                    EventActionConfig::Objective(_)
                        | EventActionConfig::ObjectiveComplete(_)
                        | EventActionConfig::ObjectiveChipHold(_)
                )
            });
        }
        scenario
    }

    /// The scenario engine, the interface event and the HUD's chip stack,
    /// on a manual clock.
    fn rig() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin));
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            0.25,
        )));
        app.init_state::<PauseStates>();
        app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
        app.init_resource::<GameObjectives>();
        app.init_resource::<GeneratedMarks>();
        app.init_resource::<ActiveUiTheme>();
        record_spent_handlers(&mut app);
        register_interface_opened(&mut app);
        app.add_plugins(ObjectiveStackPlugin);
        app
    }

    fn open(app: &mut App, resumed: Option<SavedScenario>) {
        open_scenario_run(app, &objective_handlers(), resumed);
        settle_spawns(app);
        // Past the dwell that reads an ordinary chip.
        for _ in 0..=((OBJECTIVE_DWELL_SECS / 0.25) as usize + 4) {
            app.update();
        }
    }

    fn set_pause(app: &mut App, state: PauseStates) {
        app.world_mut()
            .resource_mut::<NextState<PauseStates>>()
            .set(state);
        for _ in 0..4 {
            app.update();
        }
    }

    fn chip_up(app: &App) -> bool {
        app.world()
            .resource::<ObjectiveNotifications>()
            .is_unread(TAKE_A_JOB_OBJECTIVE)
    }

    fn save(app: &App) -> SavedScenario {
        SavedScenario::capture(&objective_handlers(), app.world())
    }

    /// The Take a job chip stays up on a fresh world until the first
    /// interface open, and that open is saved: a save taken before it brings
    /// the chip back on a Load, a save taken after it does not.
    #[test]
    fn the_take_a_job_chip_leaves_on_the_first_interface_open_for_good() {
        let mut app = rig();
        open(&mut app, None);
        assert!(chip_up(&app), "a fresh world shows the chip past its dwell");
        let before = save(&app);

        set_pause(&mut app, PauseStates::Interface);
        assert!(!chip_up(&app), "the first interface open takes the chip");
        assert!(
            app.world()
                .resource::<GameObjectives>()
                .objectives
                .is_empty(),
            "and completes its objective"
        );
        set_pause(&mut app, PauseStates::Unpaused);
        assert!(
            !chip_up(&app),
            "closing the interface does not bring it back"
        );
        let after = save(&app);

        let mut resumed = rig();
        open(&mut resumed, Some(after));
        assert!(
            !chip_up(&resumed),
            "a save taken after the open resumes without the chip"
        );

        let mut resumed = rig();
        open(&mut resumed, Some(before));
        assert!(
            chip_up(&resumed),
            "a save taken before the open resumes with the chip"
        );
        set_pause(&mut resumed, PauseStates::Interface);
        assert!(!chip_up(&resumed), "and its first open takes it");
    }
}
