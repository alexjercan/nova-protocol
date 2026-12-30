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
//! save in a saved world and Main Menu everywhere. The world plays on for a
//! moment under it, so the player sees the ship blow up.

use nova_events::prelude::Meters3;
use nova_scenario::prelude::*;

use super::pacing::{outcome_scene, OUTCOME_SCENE_SECS};
use crate::{base_content::assets::BaseContentAssets, scenario_helpers::prelude::comms};

const OPEN_WORLD_SCENARIO_ID: &str = "base/open_world";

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
    let mut start = vec![EventActionConfig::SpawnStartRole(StartRoleSpawnConfig)];
    // Directional: the rig lights the whole world, wherever the start is.
    start.extend(
        ThreePointRig::around(
            crate::base_content::base_local_name(OPEN_WORLD_SCENARIO_ID),
            Meters3::ZERO,
            25.0,
        )
        .actions(),
    );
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
                once: Some("start".into()),
                filters: vec![],
                actions: fresh_start,
            },
            ScenarioEventConfig {
                label: None,
                position: None,
                name: EventConfig::OnResume,
                once: Some("resume".into()),
                filters: vec![],
                actions: start,
            },
            ScenarioEventConfig {
                label: None,
                position: None,
                name: EventConfig::OnDestroyed,
                once: Some("ship_destroyed".into()),
                filters: vec![controlled_hull()],
                actions: vec![EventActionConfig::Outcome(OutcomeActionConfig::new(
                    ScenarioOutcomeKind::Defeat,
                    "Your ship was destroyed.",
                ))],
            },
            outcome_scene(false, OUTCOME_SCENE_SECS),
            // The first interface open, the key the held chip shows.
            ScenarioEventConfig {
                label: None,
                position: None,
                name: EventConfig::OnInterfaceOpened,
                once: Some("first_interface_open".into()),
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
                once: Some("first_job_done".into()),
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
                once: Some("first_job_handed_in".into()),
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
                once: Some("first_job_dropped".into()),
                filters: vec![job_lost()],
                actions: vec![comms(
                    STATION_CONTROL,
                    "Contract void. The target of the job is lost. The board has other work.",
                )],
            },
            // A refused bonus moves no credits and posts no line.
            ScenarioEventConfig {
                label: None,
                position: None,
                name: EventConfig::OnCreditsChanged,
                once: Some("first_delivery_bonus".into()),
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
                interface: InterfaceFeatureType::ALL.to_vec(),
            }),
        )
    }
}
