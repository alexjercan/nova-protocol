//! `PickOne`: run one action of a list, picked at random.
//!
//! The draw comes from the event world's own stream, forked from the seeded
//! `GlobalRng` when the scenario opens and kept in a save, so the same seed
//! and the same play pick the same actions.

use bevy::prelude::*;
use nova_events::prelude::*;

use crate::prelude::*;

/// Run exactly one of `choices`, each with the same chance.
///
/// Every run draws again, so a handler that repeats can say another line each
/// time. The chosen action runs in place, in the frame and with the event of
/// the handler or the step that holds the pick.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PickOneActionConfig {
    /// The actions to pick from.
    pub choices: Vec<EventActionConfig>,
}

impl EventAction<NovaEventWorld> for PickOneActionConfig {
    fn action(&self, world: &mut NovaEventWorld, info: &GameEventInfo) {
        let Some(index) = world.draw_pick(self.choices.len()) else {
            return;
        };
        debug!("PickOne: choice {index} of {}", self.choices.len());
        self.choices[index].action(world, info);
    }
}

/// What a list of actions can run in one frame, once for each choice of the
/// picks in it: an action that is not a [`PickOneActionConfig`] stands in every
/// variant, and every choice stands in at least one. Two picks side by side are
/// not paired every way.
///
/// A rule that reads the actions of one frame together has to read variants:
/// two choices of one pick never run together.
pub fn pick_variants<'a>(actions: &[&'a EventActionConfig]) -> Vec<Vec<&'a EventActionConfig>> {
    let outcomes: Vec<Vec<&EventActionConfig>> = actions
        .iter()
        .map(|action| action.outcomes())
        .filter(|outcomes| !outcomes.is_empty())
        .collect();
    let count = outcomes.iter().map(Vec::len).max().unwrap_or(1);
    (0..count)
        .map(|variant| {
            outcomes
                .iter()
                .map(|outcomes| outcomes[variant % outcomes.len()])
                .collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use bevy_rand::prelude::WyRand;
    use rand::SeedableRng as _;

    use super::*;

    fn line(text: &str) -> EventActionConfig {
        EventActionConfig::NarrativeCue(NarrativeCueActionConfig {
            objective: None,
            speaker: "WICK".to_string(),
            text: text.to_string(),
            hint: None,
            dwell: None,
            icon: None,
        })
    }

    fn pick(choices: Vec<EventActionConfig>) -> EventActionConfig {
        EventActionConfig::PickOne(PickOneActionConfig { choices })
    }

    fn seeded(seed: u64) -> NovaEventWorld {
        let mut world = NovaEventWorld::default();
        world.set_pick_rng(WyRand::from_seed(seed.to_ne_bytes()));
        world
    }

    fn run(world: &mut NovaEventWorld, times: usize) -> Vec<String> {
        let spotted = pick(vec![line("one"), pick(vec![line("two"), line("three")])]);
        let before = world.story_messages().len();
        for _ in 0..times {
            spotted.action(world, &GameEventInfo::default());
        }
        world.story_messages()[before..]
            .iter()
            .map(|message| message.text.clone())
            .collect()
    }

    #[test]
    fn a_pick_runs_one_choice_and_one_seed_repeats_it() {
        let said = run(&mut seeded(7), 40);
        assert_eq!(said.len(), 40, "one line for each run");
        for text in ["one", "two", "three"] {
            assert!(said.iter().any(|line| line == text), "{text} never ran");
        }
        assert_eq!(run(&mut seeded(7), 40), said);
        assert_ne!(run(&mut seeded(8), 40), said);
    }

    #[test]
    fn a_load_goes_on_with_the_draws_of_the_saved_run() {
        let mut world = seeded(7);
        run(&mut world, 5);
        let saved = SavedScenario {
            pick_rng: world.saved_pick_rng(),
            ..default()
        };
        let mut resumed = seeded(99);
        resumed.restore(&saved);
        assert_eq!(run(&mut resumed, 20), run(&mut world, 20));

        world.clear();
        assert!(world.saved_pick_rng().is_none(), "teardown takes it");
    }

    #[test]
    fn a_pick_with_nothing_to_draw_from_runs_nothing() {
        let mut world = seeded(7);
        pick(Vec::new()).action(&mut world, &GameEventInfo::default());
        let mut unarmed = NovaEventWorld::default();
        assert!(run(&mut unarmed, 3).is_empty());
        assert!(world.story_messages().is_empty());
    }

    #[test]
    fn a_variant_holds_one_choice_and_everything_beside_the_pick() {
        let actions = [line("always"), pick(vec![line("a"), line("b")])];
        let variants = pick_variants(&actions.iter().collect::<Vec<_>>());
        let texts: Vec<Vec<&str>> = variants
            .iter()
            .map(|variant| {
                variant
                    .iter()
                    .map(|action| match action {
                        EventActionConfig::NarrativeCue(cue) => cue.text.as_str(),
                        _ => "",
                    })
                    .collect()
            })
            .collect();
        assert_eq!(texts, [["always", "a"], ["always", "b"]]);
    }
}
