//! Scripted torpedo launches: an authored order on a bay that fires one
//! torpedo at a chosen target with no controller involved. The scenario layer
//! inserts a [`ScriptedTorpedoOrder`]; the trigger system holds the bay's
//! [`TorpedoSectionInput`] until the bay actually launches (cooldown, ammo and
//! the inactive-section gate all still apply in the spawn system), and the
//! commit system then locks the fresh projectile to the ordered target -
//! the same launch-time commit the AI and player sides perform, which is
//! also what makes the ordnance visible to hostile point defense.
//!
//! Meant for controller-less ships (dumb emplacements fired by scenario
//! timers). On an AI-controlled ship the AI's own trigger system rewrites the
//! bay input every frame and wins.

use bevy::prelude::*;
use nova_gameplay::prelude::*;

use super::{TorpedoSectionInput, TorpedoSectionPartOf, TorpedoTargetChosen, TorpedoTargetEntity};

/// A pending scripted launch on a torpedo bay section: fire when ready, then
/// commit the projectile to `target`. One-shot - the commit removes it.
#[derive(Component, Clone, Copy, Debug, Reflect)]
pub struct ScriptedTorpedoOrder {
    /// The ship the launched torpedo homes on.
    pub target: Entity,
}

/// Hold the trigger of every bay carrying an order. The bay's own gates
/// (fire cooldown, ammo, inactive section) decide when the launch actually
/// happens; the order just keeps the trigger down until it does.
pub(super) fn hold_scripted_torpedo_trigger(
    mut q_bay: Query<&mut TorpedoSectionInput, With<ScriptedTorpedoOrder>>,
) {
    for mut input in &mut q_bay {
        // Change-detection hygiene, like the AI trigger side.
        if !**input {
            **input = true;
        }
    }
}

/// Commit each fresh torpedo whose sourcing bay holds an order: target lock
/// plus the one-time [`TorpedoTargetChosen`] decision, then release the
/// trigger and consume the order. A target that died between order and
/// launch commits as a dumb-fire shot - the same rule as the AI commit.
pub(super) fn commit_scripted_torpedo(
    mut commands: Commands,
    q_torpedo: Query<
        (Entity, &TorpedoSectionPartOf),
        (
            With<TorpedoProjectileMarker>,
            Without<TorpedoTargetEntity>,
            Without<TorpedoTargetChosen>,
        ),
    >,
    mut q_bay: Query<(&ScriptedTorpedoOrder, &mut TorpedoSectionInput)>,
    q_ship_root: Query<(), With<SpaceshipRootMarker>>,
) {
    for (torpedo, part_of) in &q_torpedo {
        let Ok((order, mut input)) = q_bay.get_mut(**part_of) else {
            continue;
        };
        let target = Some(order.target).filter(|&target| q_ship_root.contains(target));

        debug!(
            "commit_scripted_torpedo: committing torpedo {:?} to target {:?}",
            torpedo, target
        );

        let mut torpedo_commands = commands.entity(torpedo);
        torpedo_commands.insert(TorpedoTargetChosen);
        if let Some(target) = target {
            torpedo_commands.insert(TorpedoTargetEntity(target));
        }
        **input = false;
        commands.entity(**part_of).remove::<ScriptedTorpedoOrder>();
    }
}
