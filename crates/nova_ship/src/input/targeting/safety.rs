//! Weapons safety: HOT while the stance is raised or a combat lock is held,
//! SAFE otherwise, with held triggers zeroed the moment safety re-engages.

use bevy::prelude::*;

use crate::prelude::*;

/// Derive the weapons safety on every managed ship: HOT while raised or
/// combat-locked, SAFE otherwise. Generic over player and AI (the AI mirror
/// maintains its CombatLock/WeaponsRaised; a ship without WeaponsHot is
/// unmanaged and unaffected).
pub(super) fn update_weapons_safety(
    mut q_ships: Query<(Option<&WeaponsRaised>, &CombatLock, &mut WeaponsHot)>,
) {
    for (raised, lock, mut hot) in q_ships.iter_mut() {
        let next = raised.is_some_and(|raised| raised.0) || lock.0.is_some();
        hot.set_if_neq(WeaponsHot(next));
    }
}

/// The trigger-interrupt (adversarial finding: the fire inputs are LATCHED
/// bools, so a press-time gate alone cannot stop a held burst): the frame the
/// safety engages, zero every weapon input on that ship - resuming fire once
/// hot again requires a fresh press. The section fire systems ALSO check
/// [`WeaponsHot`] live, so even a same-frame race cannot leak a shot.
pub(super) fn enforce_safety_trigger_interrupt(
    q_ships: Query<(Entity, &WeaponsHot), Changed<WeaponsHot>>,
    mut q_turrets: Query<(&mut TurretSectionInput, &ChildOf)>,
    mut q_torpedoes: Query<(&mut TorpedoSectionInput, &ChildOf), Without<TurretSectionInput>>,
    mut q_railguns: Query<
        (&mut RailgunSectionInput, &ChildOf),
        (Without<TurretSectionInput>, Without<TorpedoSectionInput>),
    >,
) {
    for (ship, hot) in &q_ships {
        if hot.0 {
            continue;
        }
        for (mut input, ChildOf(parent)) in &mut q_turrets {
            if *parent == ship && **input {
                **input = false;
            }
        }
        for (mut input, ChildOf(parent)) in &mut q_torpedoes {
            if *parent == ship && **input {
                **input = false;
            }
        }
        for (mut input, ChildOf(parent)) in &mut q_railguns {
            if *parent == ship && **input {
                **input = false;
            }
        }
    }
}
