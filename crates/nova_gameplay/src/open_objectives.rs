//! The open objectives of a world: what the player has to do now. One rule
//! ([`open_objectives`]) feeds the Jobs pane's current goal step and the
//! world save header, so the two never list different things.
//!
//! It reads the session resources as they stand: the held [`Jobs`], the
//! [`Chart`] for the hand-in station codes, and the role goal's
//! [`GoalProgress`] and [`GoalRecord`]. It does not know the goal kinds: a
//! milestone is the first goal step not paid, ready once its line is met.

use crate::{
    chart::prelude::Chart,
    goal::prelude::{GoalLine, GoalProgress, GoalRecord},
    inventory::prelude::{GameItems, ShipInventory},
    jobs::prelude::{job_title, JobId, Jobs},
};

/// Glob-import surface: `use nova_gameplay::open_objectives::prelude::*`.
pub mod prelude {
    pub use super::{open_objectives, OpenObjectiveType};
}

/// One thing the player has to do now.
#[derive(Clone, Debug, PartialEq)]
pub enum OpenObjectiveType {
    /// A held job.
    Job {
        /// The held job.
        id: JobId,
        /// The code the chart and the world marker call it by: `JOB-n`.
        code: String,
        /// The one line it is called by ([`job_title`]).
        title: String,
        /// Its `have / need` ([`Jobs::progress`]).
        have: u32,
        /// See `have`.
        need: u32,
        /// Only the hand-in is left ([`Jobs::is_ready`] against the hold).
        done: bool,
        /// The chart code of the station it hands in at: `STN-n`, empty
        /// while the chart has not found that station.
        hand_in: String,
    },
    /// The role goal's current step: the first one not paid.
    Milestone {
        /// Its index in the chain.
        step: usize,
        /// Its `have / need`.
        line: GoalLine,
        /// Its line is met: only the hand-in is left.
        ready: bool,
    },
}

/// Every open objective, in order: each held job in accept order with its
/// `have / need` against `hold`, then the role goal's current step. A goal
/// whose every step `record` paid lists no milestone, and neither does an
/// empty `goal`.
pub fn open_objectives(
    chart: &Chart,
    jobs: &Jobs,
    items: Option<&GameItems>,
    hold: Option<&ShipInventory>,
    goal: &GoalProgress,
    record: &GoalRecord,
) -> Vec<OpenObjectiveType> {
    let held = jobs.held().iter().map(|job| {
        let done = jobs.is_ready(job, hold);
        let (have, need) = jobs.progress(job, hold);
        OpenObjectiveType::Job {
            id: job.id.clone(),
            code: jobs.mark_code(&job.id).expect("a held job has a mark code"),
            title: job_title(job, items),
            have,
            need,
            done,
            hand_in: chart.station_code(&job.target).unwrap_or_default(),
        }
    });
    let step = record.current(goal.steps.iter().map(|step| &step.id));
    let milestone = goal
        .steps
        .get(step)
        .map(|current| OpenObjectiveType::Milestone {
            step,
            line: current.line.clone(),
            ready: current.line.is_met(),
        });
    held.chain(milestone).collect()
}

#[cfg(test)]
mod tests {
    use nova_events::prelude::{GeneratedBodyId, SectorCoord};

    use super::*;
    use crate::{
        goal::prelude::GoalStep,
        inventory::prelude::{ItemCategoryType, ItemDesign},
        jobs::prelude::{Job, JobReward, JobType},
    };

    /// Each held job lists with its code, its `have / need` and its hand-in
    /// station's code, then only the first unpaid step, ready once its line
    /// is met; a record that paid every step lists no milestone.
    #[test]
    fn the_open_objectives_list_held_jobs_and_only_the_current_goal_step() {
        let station = GeneratedBodyId::new(SectorCoord::ORIGIN, "cluster_0_0_0_station", 0);
        let mut chart = Chart::default();
        chart.find_station(&station, false, false, None, 0.0);
        let job = |slot: u32, kind: JobType| Job {
            job_id: None,
            item_ask_cr: 0,
            target_sections: 0,
            id: JobId::slot(station.clone(), slot, 0),
            kind,
            target: station.clone(),
            leg_m: 0,
            threat: 0,
            reward: JobReward::flat(100),
        };
        let procure = job(
            0,
            JobType::Delivery {
                item: "base/IronOre".into(),
                count: 4,
            },
        );
        let distress = job(
            1,
            JobType::Distress {
                caller: GeneratedBodyId::new(
                    SectorCoord::ORIGIN,
                    "cluster_0_0_0_station_job_1_0_caller",
                    0,
                ),
            },
        );
        let mut jobs = Jobs::default();
        jobs.accept(procure.clone());
        jobs.accept(distress.clone());
        jobs.mark_done(&distress.id);
        let items = GameItems::new([ItemDesign {
            id: "base/IronOre".into(),
            name: "Iron ore".into(),
            about: String::new(),
            category: ItemCategoryType::Raw,
            mass_g: 1_000,
            target_price_cr: 14,
        }]);
        let hold = ShipInventory::new(&items, 10_000, [("base/IronOre".into(), 3)]);
        let progress = GoalProgress {
            role: "Hauler".to_string(),
            title: "Cargo runs".to_string(),
            steps: vec![
                GoalStep {
                    id: "runs".into(),
                    line: GoalLine::new("Cargo runs", 3, 3),
                    reward_cr: 3_000,
                },
                GoalStep {
                    id: "station".into(),
                    line: GoalLine::new("Stations owned", 0, 1),
                    reward_cr: 10_000,
                },
            ],
        };
        let paid = |paid: &[(&str, f64)]| GoalRecord {
            paid: paid
                .iter()
                .map(|(step, at)| crate::goal::prelude::GoalPaidStep {
                    step: (*step).into(),
                    at: *at,
                })
                .collect(),
            hulls_taken: 0,
        };
        let open = open_objectives(
            &chart,
            &jobs,
            Some(&items),
            Some(&hold),
            &progress,
            &GoalRecord::default(),
        );
        assert_eq!(
            open,
            vec![
                OpenObjectiveType::Job {
                    id: procure.id.clone(),
                    code: "JOB-1".to_string(),
                    title: procure.title(&items),
                    have: 3,
                    need: 4,
                    done: false,
                    hand_in: "STN-1".to_string(),
                },
                OpenObjectiveType::Job {
                    id: distress.id.clone(),
                    code: "JOB-2".to_string(),
                    title: distress.title(&items),
                    have: 1,
                    need: 1,
                    done: true,
                    hand_in: "STN-1".to_string(),
                },
                OpenObjectiveType::Milestone {
                    step: 0,
                    line: GoalLine::new("Cargo runs", 3, 3),
                    ready: true,
                },
            ]
        );
        assert_eq!(
            open_objectives(
                &chart,
                &Jobs::default(),
                Some(&items),
                None,
                &progress,
                &paid(&[("runs", 60.0)]),
            ),
            vec![OpenObjectiveType::Milestone {
                step: 1,
                line: GoalLine::new("Stations owned", 0, 1),
                ready: false,
            }],
            "a paid step hands over to the next"
        );

        assert!(
            open_objectives(
                &chart,
                &Jobs::default(),
                Some(&items),
                None,
                &progress,
                &paid(&[("runs", 60.0), ("station", 90.0)]),
            )
            .is_empty(),
            "a met goal lists no milestone"
        );
        assert!(
            open_objectives(
                &chart,
                &Jobs::default(),
                None,
                None,
                &GoalProgress::default(),
                &GoalRecord::default(),
            )
            .is_empty(),
            "no job and no goal list nothing"
        );
    }
}
