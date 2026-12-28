//! Rig helpers shared by more than one turret submodule's tests.

use bevy::prelude::*;

use super::*;

/// The muzzle joint entity of `turret`.
pub(super) fn muzzle_entity(app: &App, turret: Entity) -> Entity {
    **app
        .world()
        .get::<TurretSectionMuzzleEntity>(turret)
        .expect("the turret records its muzzle")
}
