//! Freeze/thaw of a flying round, pairing nova_gameplay's pure flight record
//! with the turret or railgun art a live round wore.
//!
//! [`nova_gameplay::rounds::freeze_round_flight`] and `thaw_round_flight`
//! know nothing about turrets, railguns, or render meshes - they are the
//! gun-agnostic flight (pose, velocity, damage, owner, rake). This module is
//! the one gun-aware layer above them: it tells a turret bullet from a
//! railgun slug, carries the bullet's render mesh so a thaw looks the same
//! as what was saved, and re-adds the marker the gameplay pair never touches.

use bevy::prelude::*;
use nova_gameplay::prelude::{
    freeze_round_flight, thaw_round_flight, AssetRef, FrozenRoundFlight,
    RailgunSlugProjectileMarker, SavedBodyKey, TransientFreezeFault, TurretBulletProjectileMarker,
};

use super::turret_section::BulletProjectileRenderMesh;

/// `FrozenRound`, `RoundSourceType`, `freeze_round` and `thaw_round`.
pub mod prelude {
    pub use super::{freeze_round, thaw_round, FrozenRound, RoundSourceType};
}

/// A flying round as a save keeps it: the gun-agnostic flight record plus
/// which gun fired it.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FrozenRound {
    /// The round's pose, velocity, damage, owner and rake.
    pub flight: FrozenRoundFlight,
    /// Which gun fired it, and the art a thaw must re-add beside it.
    pub source: RoundSourceType,
}

/// Which gun fired a round, and the one piece of its render state that does
/// not live on [`FrozenRoundFlight`].
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum RoundSourceType {
    /// A turret bullet. Carries the `BulletProjectileRenderMesh` the live
    /// round wore: `insert_projectile_render` requires one beside the
    /// marker, and without it a thaw would log that observer's `error!`.
    Turret {
        /// The authored projectile mesh, or `None` for the default art by
        /// damage type.
        render_mesh: Option<AssetRef<WorldAsset>>,
    },
    /// A railgun slug. No per-round render state to carry.
    Railgun,
}

/// The round `entity` is riding, as a value a save can keep. `key` names
/// each body a raking slug's rake points at.
///
/// # Errors
///
/// Whatever [`freeze_round_flight`] returns.
///
/// # Panics
///
/// If `entity` carries neither [`TurretBulletProjectileMarker`] nor
/// [`RailgunSlugProjectileMarker`] - every `GunRoundMarker` entity nova spawns
/// is one or the other, so this is a bug in the caller, not a save-time
/// condition. If a turret round's render mesh is a code-built
/// `AssetRef::Handle` with no authorable path: that value has no RON form
/// (`AssetRef`'s `Serialize` impl errors on it), so this fails loudly, naming
/// the round, instead of failing inside a later RON write with no entity to
/// point at.
pub fn freeze_round(
    world: &World,
    entity: Entity,
    key: &SavedBodyKey,
) -> Result<FrozenRound, TransientFreezeFault> {
    let flight = freeze_round_flight(world, entity, key)?;
    let source = if world.get::<TurretBulletProjectileMarker>(entity).is_some() {
        let render_mesh = world
            .get::<BulletProjectileRenderMesh>(entity)
            .unwrap_or_else(|| {
                panic!("freeze_round: turret round {entity} carries no BulletProjectileRenderMesh")
            })
            .0
            .clone();
        if render_mesh
            .as_ref()
            .is_some_and(|mesh| mesh.path().is_none())
        {
            panic!(
                "freeze_round: turret round {entity} carries a code-built render mesh handle \
                 with no asset path, which cannot be saved"
            );
        }
        RoundSourceType::Turret { render_mesh }
    } else if world.get::<RailgunSlugProjectileMarker>(entity).is_some() {
        RoundSourceType::Railgun
    } else {
        panic!("freeze_round: round {entity} is neither a turret bullet nor a railgun slug");
    };
    Ok(FrozenRound { flight, source })
}

/// Spawns the thawed round and returns it.
///
/// Carries `Allegiance` when the flight had it (see [`thaw_round_flight`]'s
/// doc for why it is inserted here rather than in its own bundle), and the
/// turret or railgun marker and art -
/// without `TurretSectionPartOf`, `TurretSectionMuzzleEntity` or a wake. Those
/// feed only the launch cues and the wake effect, and a resumed round was not
/// launched. A raking slug's `RoundRake` is the caller's: its saved
/// bodies resolve only once every saved transient is spawned
/// ([`RoundRake::resumed`](nova_gameplay::prelude::RoundRake::resumed)).
pub fn thaw_round(commands: &mut Commands, round: &FrozenRound, owner: Entity) -> Entity {
    let mut entity = commands.spawn(thaw_round_flight(&round.flight, owner));
    if let Some(allegiance) = round.flight.allegiance {
        entity.insert(allegiance);
    }
    match &round.source {
        RoundSourceType::Turret { render_mesh } => {
            entity.insert((
                Name::new("Turret Projectile"),
                TurretBulletProjectileMarker,
                BulletProjectileRenderMesh(render_mesh.clone()),
            ));
        }
        RoundSourceType::Railgun => {
            entity.insert((Name::new("Railgun Slug"), RailgunSlugProjectileMarker));
        }
    }
    entity.id()
}
