//! Scenario writes to the player's research.

use bevy::prelude::*;
use nova_events::prelude::*;
use nova_gameplay::prelude::*;

use crate::prelude::*;

/// Finish one research node for the player, with every node it needs.
///
/// It costs no packs and no time. The nodes are done, as if the player had
/// researched them ([`PlayerResearch::unlock`]): they leave the queue, and
/// the sections and recipes they open can be used at once. Nodes the player
/// already has stay as they are, so a second run changes nothing and a node
/// that repeats gains no level. `OnResearched` does not fire: it reports the
/// player's own research.
#[derive(Clone, Debug, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct GrantResearchActionConfig {
    /// The research node to finish. An unknown node is a lint error.
    pub node: ResearchNodeDesignId,
}

impl EventAction<NovaEventWorld> for GrantResearchActionConfig {
    fn action(&self, world: &mut NovaEventWorld, _: &GameEventInfo) {
        let node = self.node.clone();
        debug!("GrantResearch: '{node}'");

        world.push_command(move |commands| {
            commands.queue(move |world: &mut World| grant_research(world, &node));
        });
    }
}

fn grant_research(world: &mut World, node: &ResearchNodeDesignId) {
    world.resource_scope(|world, tree: Mut<GameResearchTree>| {
        let mut research = world.resource_mut::<PlayerResearch>();
        // `unlock` adds a level to a done node that repeats.
        if research.done.contains(node) {
            return;
        }
        // The panes rebuild on a change, so mark only a real one.
        let unlocked = research
            .bypass_change_detection()
            .unlock(&tree, node)
            .expect("only a further level of a done node can be refused");
        if !unlocked.is_empty() {
            info!("GrantResearch: '{node}' finishes {unlocked:?}");
            research.set_changed();
        }
    });
}

#[cfg(test)]
mod tests {
    use nova_gameplay::test_support::{test_research_tree, test_section_recipe};

    use super::*;

    fn ids(nodes: &[&str]) -> std::collections::BTreeSet<ResearchNodeDesignId> {
        nodes.iter().map(|node| (*node).into()).collect()
    }

    /// The test tree with a turret behind `base/t3`, which repeats.
    fn research_world() -> World {
        let recipe = test_section_recipe("turret", &[("base/Panel", 1)]);
        let mut nodes = test_research_tree(&[]);
        let last = nodes.last_mut().expect("the test tree has nodes");
        last.effects
            .push(ResearchEffectType::UnlockRecipe(recipe.id.clone()));
        last.repeats = true;
        let tree = GameResearchTree::new(nodes);

        let mut world = World::new();
        world.init_resource::<NovaEventWorld>();
        world.init_resource::<GameObjectives>();
        world.insert_resource(PlayerResearch::new(&tree, &[]));
        world.insert_resource(GameRecipes([(recipe.id.clone(), recipe)].into()));
        world.insert_resource(tree);
        world
    }

    fn run(world: &mut World, node: &str) {
        let action = GrantResearchActionConfig { node: node.into() };
        action.action(
            &mut world.resource_mut::<NovaEventWorld>(),
            &GameEventInfo::default(),
        );
        NovaEventWorld::state_to_world_system(world);
        world.flush();
    }

    fn turret_fits(world: &World) -> bool {
        SectionFitting::at(
            world.resource::<GameResearchTree>(),
            world.resource::<GameRecipes>(),
            world.resource::<PlayerResearch>(),
        )
        .allows("turret")
        .is_ok()
    }

    #[test]
    fn a_grant_finishes_the_node_and_its_needs_and_opens_the_section() {
        let mut world = research_world();
        world
            .resource_mut::<PlayerResearch>()
            .set_queue(vec!["base/t2".into(), "base/t3".into()]);
        assert!(!turret_fits(&world));

        run(&mut world, "base/t3");

        let research = world.resource::<PlayerResearch>();
        assert_eq!(research.done, ids(&["base/t1_core", "base/t2", "base/t3"]));
        assert!(research.queue.is_empty());
        assert!(turret_fits(&world));
    }

    #[test]
    fn a_second_grant_changes_nothing() {
        let mut world = research_world();
        run(&mut world, "base/t3");
        let first = world.resource::<PlayerResearch>().clone();
        world.clear_trackers();

        run(&mut world, "base/t3");
        run(&mut world, "base/t2");

        assert_eq!(*world.resource::<PlayerResearch>(), first);
        assert!(!world.is_resource_changed::<PlayerResearch>());
    }
}
