//! The Hull Sections view's craft queue, using the Inventory pane's rows.

use bevy::prelude::*;
use nova_gameplay::prelude::*;
use nova_ship::prelude::CraftStations;

use super::{
    scene::{HullRuntime, HullViewType},
    sections::{HullSubjectType, HullViewSubject},
};
use crate::{
    craft::{player_site, queue_view, spawn_job_head, spawn_steps, PlayerCraftQuery, QueueView},
    icons::InterfaceIcons,
    inventory::InventoryShips,
    observe::CraftStepView,
};

/// The name of the Sections view's craft queue, for driven runs.
pub const HULL_QUEUE_PANEL: &str = "HullQueuePanel";

/// The In progress panel, shown only while it holds a craft step.
#[derive(Component)]
pub(crate) struct HullQueuePanel;

/// The In progress panel's head.
#[derive(Component)]
pub(crate) struct HullQueueHead;

/// The In progress panel's rows and what they last drew.
#[derive(Component, Default)]
pub(crate) struct HullQueueRows(Option<QueueView>);

impl HullQueueRows {
    /// The In progress rows as drawn.
    pub(super) fn observe(&self) -> Vec<CraftStepView> {
        self.0.iter().flat_map(QueueView::observe).collect()
    }
}

/// Draw only the controlled hull's craft steps, regardless of section selection.
#[expect(
    clippy::too_many_arguments,
    reason = "the craft site and the panel's parts"
)]
pub(crate) fn update_hull_queue(
    mut commands: Commands,
    runtime: Res<HullRuntime>,
    subject: Res<HullViewSubject>,
    recipes: Option<Res<GameRecipes>>,
    icons: Res<InterfaceIcons>,
    (ships, q_player, stations): (InventoryShips, PlayerCraftQuery, CraftStations),
    mut q_rows: Query<(Entity, &mut HullQueueRows)>,
    mut q_panel: Query<&mut Node, With<HullQueuePanel>>,
    q_head: Query<Entity, With<HullQueueHead>>,
) {
    let view = (runtime.active
        && runtime.view() == HullViewType::Sections
        && subject.0 == HullSubjectType::Player)
        .then(|| {
            let recipes = recipes.as_deref()?;
            let (_, queue, _) = q_player.single().ok()?;
            let queue = queue.filter(|queue| !queue.steps.is_empty())?;
            let site = player_site(&ships, &q_player, &stations)?;
            Some(queue_view(queue, recipes, ships.items(), &site))
        })
        .flatten();
    for (entity, mut drawn) in &mut q_rows {
        if drawn.0 == view {
            continue;
        }
        commands.entity(entity).despawn_children();
        if let Some(view) = &view {
            commands
                .entity(entity)
                .with_children(|rows| spawn_steps(rows, view, &icons));
        }
        for head in &q_head {
            commands.entity(head).despawn_children();
            if view.is_some() {
                commands.entity(head).with_children(spawn_job_head);
            }
        }
        for mut node in &mut q_panel {
            node.display = if view.is_some() {
                Display::Flex
            } else {
                Display::None
            };
        }
        drawn.0.clone_from(&view);
    }
}
