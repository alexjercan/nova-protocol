//! The role goal's session resources: the saved facts, [`GoalRecord`], and
//! what the Map and the Jobs pane show this frame, [`GoalProgress`]; the
//! hand-in rule ([`plan_goal_hand_in`]) and the two events a step raises.
//!
//! A start role's goal is content (`RoleGoal` in `nova_scenario`): a finite
//! chain of steps, each a predicate over facts the world save carries (the
//! jobs the player handed in, the stations the player owns and the ships the
//! player raided, the one fact the record itself counts) and a
//! reward. The open world crate derives the progress every frame and raises
//! [`GoalStepDone`] when the current step turns met; the Jobs pane hands the
//! step in from anywhere, pays its reward and stamps the record with the
//! step's authored [`GoalStepDesignId`]. The first step in goal order that is
//! not paid is the current step; with every step paid the goal is met. A
//! paid step stays paid when the goal's steps are inserted or reordered. The Map's chart view, the Jobs pane and the save header read
//! both resources. They live here, below the world crates, for the same
//! reason the chart and the jobs do: the interface cannot depend on the
//! world crates. A world save carries the record beside the jobs, a Load
//! puts it back on the arming frame, and both clear with the frozen ledger.

use std::collections::BTreeSet;

use bevy::prelude::*;

use crate::inventory::prelude::{CreditChangeCauseType, ShipCredits, ShipInventoryReports};

/// Glob-import surface: `use nova_gameplay::goal::prelude::*`.
pub mod prelude {
    pub use super::{
        apply_goal_hand_in, plan_goal_hand_in, GoalHandInRefusalType, GoalLine, GoalPaidStep,
        GoalProgress, GoalRecord, GoalRecordFault, GoalStep, GoalStepDesignId, GoalStepDone,
        GoalStepHandedIn,
    };
}

/// The authored id of one step of a start role's goal, unique in that goal:
/// what the [`GoalRecord`] records a paid step by.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(transparent))]
pub struct GoalStepDesignId(pub String);

impl GoalStepDesignId {
    /// The authored id.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for GoalStepDesignId {
    fn from(id: &str) -> Self {
        Self(id.to_owned())
    }
}

impl From<String> for GoalStepDesignId {
    fn from(id: String) -> Self {
        Self(id)
    }
}

impl std::fmt::Display for GoalStepDesignId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One paid goal step: which step, and when it was handed in.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct GoalPaidStep {
    /// The step's authored id.
    pub step: GoalStepDesignId,
    /// Play seconds on the world clock at its hand-in.
    pub at: f64,
}

/// The saved facts of the role goal: each paid step by its id with its
/// play-time stamp, and the ships the player raided.
///
/// The Jobs pane pushes one entry per step hand-in, with the world clock's
/// reading, and nothing takes one back while the world stands: a hand-in
/// cannot be undone, and a station sold later does not unmake a paid step.
/// A save that pays a step the role's goal lacks or pays one twice, whose
/// stamps run backwards in hand-in order, or stand ahead of its clock is
/// refused. The record is saved and shown only: the world does not react to
/// a met goal.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct GoalRecord {
    /// Each paid step, in hand-in order.
    pub paid: Vec<GoalPaidStep>,
    /// Ships the player or a fleet escort neutralized, on any side, of any
    /// civilization or none, but never a station or a ship of the player's
    /// own: the count an outlaw step reads. Counted for every role, so
    /// the record means the same whichever goal reads it.
    pub hulls_taken: u32,
}

impl GoalRecord {
    /// When the step `step` was handed in, or `None` while it is not paid.
    pub fn paid_at(&self, step: &GoalStepDesignId) -> Option<f64> {
        self.paid
            .iter()
            .find(|paid| paid.step == *step)
            .map(|paid| paid.at)
    }

    /// The index of the current step in `steps`, the goal's steps in order:
    /// the first one not paid, or `steps`' length once every step is paid.
    pub fn current<'a>(&self, steps: impl IntoIterator<Item = &'a GoalStepDesignId>) -> usize {
        let mut count = 0;
        for step in steps {
            if self.paid_at(step).is_none() {
                return count;
            }
            count += 1;
        }
        count
    }

    /// The play time the goal of `steps` was met at: the latest stamp once
    /// every step is paid; `None` while one stands, and for a goal of no step.
    pub fn met_at<'a>(&self, steps: impl IntoIterator<Item = &'a GoalStepDesignId>) -> Option<f64> {
        let mut met = None;
        for step in steps {
            let at = self.paid_at(step)?;
            met = Some(met.map_or(at, |before: f64| before.max(at)));
        }
        met
    }

    /// Forget the stamps and the count: the world on hand is gone.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Whether a saved record is one a session could have written for a
    /// goal of `steps`: each paid step is one of `steps`, paid once, and its
    /// stamp is finite, at least zero, at least the one handed in before it
    /// and at most `clock_seconds`, the saved clock.
    ///
    /// # Errors
    ///
    /// [`GoalRecordFault::UnknownStep`] for a paid step `steps` lacks; the
    /// step paid twice or the stamp that is out of order, named, as
    /// [`GoalRecordFault::Invalid`].
    pub fn validate<'a>(
        &self,
        steps: impl IntoIterator<Item = &'a GoalStepDesignId>,
        clock_seconds: f64,
    ) -> Result<(), GoalRecordFault> {
        let steps: BTreeSet<&GoalStepDesignId> = steps.into_iter().collect();
        let mut seen = BTreeSet::new();
        let mut before = 0.0;
        for GoalPaidStep { step, at } in &self.paid {
            if !steps.contains(step) {
                return Err(GoalRecordFault::UnknownStep(step.clone()));
            }
            if !seen.insert(step) {
                return Err(GoalRecordFault::Invalid(format!(
                    "the goal record pays the step '{step}' twice"
                )));
            }
            let at = *at;
            if !(at.is_finite() && at >= before && at <= clock_seconds) {
                return Err(GoalRecordFault::Invalid(format!(
                    "goal step '{step}' is stamped paid at {at} s of play, outside {before}..={clock_seconds}"
                )));
            }
            before = at;
        }
        Ok(())
    }
}

/// Why a saved [`GoalRecord`] does not fit the role's goal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GoalRecordFault {
    /// A paid step the role's goal does not have. A save refuses it as a
    /// missing reference.
    UnknownStep(GoalStepDesignId),
    /// A step paid twice or a stamp out of order: a record no session wrote.
    Invalid(String),
}

impl std::fmt::Display for GoalRecordFault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownStep(step) => write!(
                f,
                "the goal record pays the step '{step}', which the role's goal does not have"
            ),
            Self::Invalid(fault) => f.write_str(fault),
        }
    }
}

/// What the Map and the Jobs pane show for the role goal this frame: its
/// heading and each step's `have / need` line with its reward. Derived from
/// saved facts every frame, never saved. Empty off the open world.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct GoalProgress {
    /// The start role's name, as the role picker shows it: the Jobs pane's
    /// Goal head names it.
    pub role: String,
    /// The goal's heading, as the role authored it.
    pub title: String,
    /// Each step in chain order, with what the save shows.
    pub steps: Vec<GoalStep>,
}

impl GoalProgress {
    /// Whether there is no goal to show.
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }
}

/// One step of a goal as the save shows it: its id, line and reward.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GoalStep {
    /// The step's authored id.
    pub id: GoalStepDesignId,
    /// What the step counts.
    pub line: GoalLine,
    /// What its hand-in pays.
    pub reward_cr: u32,
}

/// One count of a goal: what the save shows against what the goal asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GoalLine {
    /// What is counted, as the Map prints it.
    pub label: String,
    /// What the save shows.
    pub have: u64,
    /// What the goal asks for.
    pub need: u64,
}

impl GoalLine {
    /// A line labelled `label` reading `have / need`.
    pub fn new(label: &str, have: u64, need: u64) -> Self {
        Self {
            label: label.to_string(),
            have,
            need,
        }
    }

    /// Whether `have` reaches `need`.
    pub fn is_met(&self) -> bool {
        self.have >= self.need
    }
}

/// Why a goal step's hand-in is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoalHandInRefusalType {
    /// The session has no goal, or the step is past its chain.
    NoGoal,
    /// The step is paid already, or an earlier step is not.
    NotCurrent,
    /// The step's line is short of its need.
    NotMet,
    /// The payout would overflow the player's balance.
    CreditOverflow,
}

/// The reward the hand-in of `step` pays, if `progress` and `record` allow
/// it: the step is in the chain, it is the current one and its line is met.
///
/// # Errors
///
/// The [`GoalHandInRefusalType`] that blocks it.
pub fn plan_goal_hand_in(
    progress: &GoalProgress,
    record: &GoalRecord,
    step: usize,
) -> Result<u32, GoalHandInRefusalType> {
    let Some(goal_step) = progress.steps.get(step) else {
        return Err(GoalHandInRefusalType::NoGoal);
    };
    if step != record.current(progress.steps.iter().map(|step| &step.id)) {
        return Err(GoalHandInRefusalType::NotCurrent);
    }
    if !goal_step.line.is_met() {
        return Err(GoalHandInRefusalType::NotMet);
    }
    Ok(goal_step.reward_cr)
}

/// Pay and stamp a charter step as one transaction. No station funds the payout.
///
/// # Errors
///
/// A refused step or an overflowing balance leaves the record and hold unchanged.
pub fn apply_goal_hand_in(
    progress: &GoalProgress,
    record: &mut GoalRecord,
    step: usize,
    play_seconds: f64,
    credits: &mut ShipCredits,
    reports: &mut ShipInventoryReports,
) -> Result<GoalStepHandedIn, GoalHandInRefusalType> {
    let reward_cr = plan_goal_hand_in(progress, record, step)?;
    let paid_cr = credits
        .0
        .checked_add(reward_cr)
        .ok_or(GoalHandInRefusalType::CreditOverflow)?;
    reports.change_credits(credits, paid_cr, CreditChangeCauseType::GoalReward);
    record.paid.push(GoalPaidStep {
        step: progress.steps[step].id.clone(),
        at: play_seconds,
    });
    Ok(GoalStepHandedIn { step, reward_cr })
}

/// Raised by the open world the frame the current goal step reads met: its
/// line turned met, or it became current already met. Never on a Load, a
/// New Game or the first frame a goal is read.
#[derive(Event, Clone, Copy, Debug, PartialEq, Eq)]
pub struct GoalStepDone {
    /// The step's index in the chain.
    pub step: usize,
    /// What its hand-in pays.
    pub reward_cr: u32,
}

/// Raised by the Jobs pane once a goal step's hand-in is paid and stamped.
/// Only the pane raises it: a Load restores paid steps without it.
#[derive(Event, Clone, Copy, Debug, PartialEq, Eq)]
pub struct GoalStepHandedIn {
    /// The step's index in the chain.
    pub step: usize,
    /// What its hand-in paid.
    pub reward_cr: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A record paying `paid`, each `(step, stamp)` in hand-in order.
    fn record(paid: &[(&str, f64)]) -> GoalRecord {
        GoalRecord {
            paid: paid
                .iter()
                .map(|(step, at)| GoalPaidStep {
                    step: (*step).into(),
                    at: *at,
                })
                .collect(),
            hulls_taken: 0,
        }
    }

    fn ids(steps: &[&str]) -> Vec<GoalStepDesignId> {
        steps.iter().map(|step| (*step).into()).collect()
    }

    /// A two-step kill list: three bounties for 3,000 cr, then one station
    /// for 10,000 cr.
    fn kill_list(bounties: u64, stations: u64) -> GoalProgress {
        GoalProgress {
            role: "Bounty hunter".to_string(),
            title: "A kill list".to_string(),
            steps: vec![
                GoalStep {
                    id: "bounties".into(),
                    line: GoalLine::new("Bounties handed in", bounties, 3),
                    reward_cr: 3_000,
                },
                GoalStep {
                    id: "station".into(),
                    line: GoalLine::new("Stations owned", stations, 1),
                    reward_cr: 10_000,
                },
            ],
        }
    }

    /// A paid step the goal lacks, or a step paid twice, refuses the save.
    #[test]
    fn a_paid_step_the_goal_lacks_or_paid_twice_refuses_the_save() {
        let goal = ids(&["bounties", "station"]);
        assert!(record(&[]).validate(&goal, 0.0).is_ok());
        assert!(record(&[("bounties", 5.0), ("station", 9.0)])
            .validate(&goal, 9.0)
            .is_ok());
        assert_eq!(
            record(&[("bounties", 5.0), ("scout", 6.0)]).validate(&goal, 9.0),
            Err(GoalRecordFault::UnknownStep("scout".into())),
            "a step the goal does not have"
        );
        assert_eq!(
            record(&[("bounties", 5.0), ("bounties", 6.0)]).validate(&goal, 9.0),
            Err(GoalRecordFault::Invalid(
                "the goal record pays the step 'bounties' twice".to_string()
            )),
            "one step paid twice"
        );
    }

    /// A stamp ahead of the clock, below zero, not finite or earlier than
    /// the hand-in before it is refused; stamps in order within the clock
    /// pass.
    #[test]
    fn an_out_of_order_or_ahead_of_clock_stamp_refuses_the_save() {
        let goal = ids(&["bounties", "station"]);
        assert!(record(&[("bounties", 5.0), ("station", 5.0)])
            .validate(&goal, 5.0)
            .is_ok());
        for at in [5.5, -1.0, f64::NAN, f64::INFINITY] {
            assert!(
                record(&[("bounties", at)]).validate(&goal, 5.0).is_err(),
                "{at}"
            );
        }
        let error = record(&[("bounties", 4.0), ("station", 3.0)])
            .validate(&goal, 5.0)
            .expect_err("handed in before the step before it")
            .to_string();
        assert!(error.contains("goal step 'station'"), "{error}");
    }

    /// The goal is met at the latest stamp once every step is paid, and a
    /// goal of no step is never met.
    #[test]
    fn the_goal_is_met_at_the_latest_paid_stamp() {
        let goal = ids(&["bounties", "station"]);
        assert_eq!(record(&[("bounties", 5.0)]).met_at(&goal), None);
        assert_eq!(
            record(&[("bounties", 5.0), ("station", 9.0)]).met_at(&goal),
            Some(9.0)
        );
        assert_eq!(record(&[]).met_at(&ids(&[])), None);
    }

    /// Paid steps keep by id when the goal is reordered or gains a step: the
    /// current step is the first unpaid one in the new order, a paid step
    /// is never current again, and the goal is met only once every step is.
    #[test]
    fn paid_steps_survive_an_inserted_or_reordered_step() {
        let paid = record(&[("bounties", 5.0)]);
        assert_eq!(paid.current(&ids(&["bounties", "station"])), 1);
        assert_eq!(paid.current(&ids(&["station", "bounties"])), 0);
        assert_eq!(paid.current(&ids(&["scout", "bounties", "station"])), 0);
        let both = record(&[("bounties", 5.0), ("station", 9.0)]);
        assert_eq!(both.current(&ids(&["station", "bounties"])), 2);
        assert_eq!(both.met_at(&ids(&["station", "bounties"])), Some(9.0));
        assert_eq!(both.met_at(&ids(&["bounties", "scout", "station"])), None);
        assert_eq!(both.current(&ids(&["bounties", "scout", "station"])), 1);
    }

    #[test]
    fn a_met_current_step_pays_its_reward() {
        assert_eq!(
            plan_goal_hand_in(&kill_list(3, 0), &record(&[]), 0),
            Ok(3_000)
        );
        assert_eq!(
            plan_goal_hand_in(&kill_list(3, 1), &record(&[("bounties", 5.0)]), 1),
            Ok(10_000)
        );
    }

    /// A step short of its need, a step paid already, a step after the
    /// current one and a step past the chain are each refused.
    #[test]
    fn a_step_that_is_not_met_or_not_current_is_refused() {
        assert_eq!(
            plan_goal_hand_in(&kill_list(2, 0), &record(&[]), 0),
            Err(GoalHandInRefusalType::NotMet)
        );
        assert_eq!(
            plan_goal_hand_in(&kill_list(3, 1), &record(&[("bounties", 5.0)]), 0),
            Err(GoalHandInRefusalType::NotCurrent)
        );
        assert_eq!(
            plan_goal_hand_in(&kill_list(3, 1), &record(&[]), 1),
            Err(GoalHandInRefusalType::NotCurrent)
        );
        assert_eq!(
            plan_goal_hand_in(
                &kill_list(3, 1),
                &record(&[("bounties", 5.0), ("station", 6.0)]),
                2
            ),
            Err(GoalHandInRefusalType::NoGoal)
        );
        assert_eq!(
            plan_goal_hand_in(&GoalProgress::default(), &record(&[]), 0),
            Err(GoalHandInRefusalType::NoGoal)
        );
    }
}
