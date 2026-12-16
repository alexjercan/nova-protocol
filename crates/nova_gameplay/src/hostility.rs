//! Combat hostility: who is hostile to whom, and no more. A civilization's
//! diplomacy toward the player is its
//! [`RelationType`](crate::civilization::RelationType), a separate model.
//!
//! The game needs exactly three answers about any pair of entities - own,
//! hostile, or neutral - to drive AI target selection and HUD coloring. This
//! module provides an [`Allegiance`] component and a pure [`hostility`] resolver
//! over optional allegiances, so callers can pass `Option<&Allegiance>`
//! straight from a query and unmarked entities (asteroids, debris) resolve as
//! neutral. A fuller faction system (alliances, reputation) is deliberately out
//! of scope.
//!
//! Two ship-local exceptions ride beside the allegiance. A
//! [`RetaliationTarget`] makes a ship and the one ship it answers hostile to
//! each other without changing either side. A [`CivilizationHostility`] on
//! both makes two generated bodies of civilizations that are Enemy with each
//! other hostile to each other, whatever their sides toward the player.
//! Neither exception makes a pair less hostile: the sides still decide every
//! other pair. [`ship_hostility`] is the resolver for any pair of ships;
//! [`hostility`] stays the side-only rule it falls back to.

use bevy::prelude::*;

use crate::{
    civilization::{CivilizationHostility, HullIdentity},
    projectile_hooks::ProjectileOwner,
};

/// `HostilityType`, `Allegiance`, the `hostility` helper and `NovaHostilityPlugin`.
pub mod prelude {
    pub use super::{
        hostility, projectile_party, ship_hostility, ship_party, Allegiance, HostilityParty,
        HostilityTerms, HostilityType, NovaHostilityPlugin, RetaliationTarget,
    };
}

/// Which side an entity fights for. Lives on ship roots (the Player/AI
/// spaceship markers require it) and is copied onto projectiles at spawn so
/// "your own torpedo" keeps reading as yours even if the shooter dies.
/// Serde: authorable in scenario RON via `SpaceshipConfig.allegiance`
/// (neutral haulers, scripted bystanders).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[reflect(Component)]
pub enum Allegiance {
    /// The player's side.
    Player,
    /// The hostile AI side.
    Enemy,
    /// Unaligned: bystanders and scripted haulers, hostile to no one.
    Neutral,
}

/// What two entities are to each other in a fight, resolved by [`hostility`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Reflect)]
pub enum HostilityType {
    /// Same combatant side: an entity and its own ship/projectiles/allies.
    Own,
    /// Opposing combatant sides: valid targets for each other.
    Hostile,
    /// Everything else: bystanders, unmarked bodies, anything neutral.
    Neutral,
}

/// Resolve the hostility between two entities' allegiances, as taken from a
/// query (`None` = the entity carries no [`Allegiance`] and is a bystander).
///
/// Only combatant sides relate strongly: Player and Enemy are [`HostilityType::Hostile`]
/// to each other and [`HostilityType::Own`] to themselves. A [`Allegiance::Neutral`]
/// or missing allegiance on either side resolves [`HostilityType::Neutral`] - two
/// neutral asteroids are not each other's "own" in any meaningful sense.
pub fn hostility(a: Option<&Allegiance>, b: Option<&Allegiance>) -> HostilityType {
    match (a, b) {
        (Some(Allegiance::Player), Some(Allegiance::Player))
        | (Some(Allegiance::Enemy), Some(Allegiance::Enemy)) => HostilityType::Own,
        (Some(Allegiance::Player), Some(Allegiance::Enemy))
        | (Some(Allegiance::Enemy), Some(Allegiance::Player)) => HostilityType::Hostile,
        _ => HostilityType::Neutral,
    }
}

/// The one ship this ship answers with fire although their sides are not
/// hostile: the most recent ship that damaged an armed Neutral AI ship. Its
/// allegiance and its civilization's side stay as they were; [`ship_hostility`]
/// reads the pair as hostile while this names the other ship. The AI sets it
/// on a hit and clears it when the target is lost or leaves the ship's
/// territory, or the ship stops being Neutral. Required by the AI ship
/// marker; `None` on every calm ship.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq, Deref, DerefMut, Reflect)]
#[reflect(Component)]
pub struct RetaliationTarget(pub Option<Entity>);

/// One side of a [`ship_hostility`] question, as taken from a query.
#[derive(Debug, Clone, Copy)]
pub struct HostilityParty<'a> {
    /// The entity asked about.
    pub entity: Entity,
    /// Its side; `None` is a bystander.
    pub allegiance: Option<&'a Allegiance>,
    /// The ship it answers, if it is a ship that can retaliate.
    pub retaliation: Option<&'a RetaliationTarget>,
    /// Its civilization and that civilization's enemies, if it is a live
    /// generated body of one.
    pub civilization: Option<&'a CivilizationHostility>,
}

/// Resolve the hostility between two entities with the ship-local
/// exceptions: either one retaliating against the other, or both belonging
/// to civilizations that are Enemy with each other
/// ([`CivilizationHostility::hostile_to`]), makes the pair
/// [`HostilityType::Hostile`]; otherwise their sides decide through [`hostility`].
/// A Neutral ship answering a third ship stays Neutral to everyone else, and
/// a friendly or neutral pair of civilizations keeps its sides' hostility.
pub fn ship_hostility(a: HostilityParty<'_>, b: HostilityParty<'_>) -> HostilityType {
    let answers = |party: HostilityParty<'_>, other: Entity| {
        party
            .retaliation
            .is_some_and(|target| target.0 == Some(other))
    };
    if answers(a, b.entity) || answers(b, a.entity) {
        return HostilityType::Hostile;
    }
    if let (Some(a), Some(b)) = (a.civilization, b.civilization) {
        if a.hostile_to(b) {
            return HostilityType::Hostile;
        }
    }
    hostility(a.allegiance, b.allegiance)
}

/// The ship-local terms of a [`HostilityParty`], as a query reads them off a
/// ship root: what it answers and its civilization.
pub type HostilityTerms = (
    Option<&'static RetaliationTarget>,
    Option<&'static CivilizationHostility>,
);

/// The [`HostilityParty`] a projectile stands for: its owner ship, so a
/// retaliation pair and two ships of hostile civilizations also read each
/// other's torpedoes and slugs as hostile while the owner lives. The side is
/// the projectile's own, copied from the owner at launch.
pub fn projectile_party<'a>(
    projectile: Entity,
    allegiance: Option<&'a Allegiance>,
    owner: Option<&ProjectileOwner>,
    terms: &'a Query<HostilityTerms>,
) -> HostilityParty<'a> {
    ship_party(owner.map_or(projectile, |owner| owner.0), allegiance, terms)
}

/// The [`HostilityParty`] of the ship `entity` on `allegiance`, with its
/// ship-local terms read off `terms`. An entity the query does not match
/// has none.
pub fn ship_party<'a>(
    entity: Entity,
    allegiance: Option<&'a Allegiance>,
    terms: &'a Query<HostilityTerms>,
) -> HostilityParty<'a> {
    let (retaliation, civilization) = terms.get(entity).unwrap_or((None, None));
    HostilityParty {
        entity,
        allegiance,
        retaliation,
        civilization,
    }
}

/// Registers the [`Allegiance`] component for reflection so the faction model
/// serializes and inspects; adds no systems (resolution is the pure
/// [`hostility`] function, called on demand).
pub struct NovaHostilityPlugin;

impl Plugin for NovaHostilityPlugin {
    fn build(&self, app: &mut App) {
        trace!("NovaHostilityPlugin: build");

        app.register_type::<Allegiance>();
        app.register_type::<RetaliationTarget>();
        app.register_type::<CivilizationHostility>();
        app.register_type::<HullIdentity>();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hostility_matrix() {
        use Allegiance::*;

        // Combatant sides: own to themselves, hostile to each other (both ways).
        assert_eq!(hostility(Some(&Player), Some(&Player)), HostilityType::Own);
        assert_eq!(hostility(Some(&Enemy), Some(&Enemy)), HostilityType::Own);
        assert_eq!(
            hostility(Some(&Player), Some(&Enemy)),
            HostilityType::Hostile
        );
        assert_eq!(
            hostility(Some(&Enemy), Some(&Player)),
            HostilityType::Hostile
        );

        // Neutral allegiance never relates strongly, not even to itself.
        assert_eq!(
            hostility(Some(&Neutral), Some(&Neutral)),
            HostilityType::Neutral
        );
        assert_eq!(
            hostility(Some(&Neutral), Some(&Player)),
            HostilityType::Neutral
        );
        assert_eq!(
            hostility(Some(&Enemy), Some(&Neutral)),
            HostilityType::Neutral
        );

        // Missing allegiance = bystander, regardless of the other side.
        assert_eq!(hostility(None, Some(&Player)), HostilityType::Neutral);
        assert_eq!(hostility(Some(&Enemy), None), HostilityType::Neutral);
        assert_eq!(hostility(None, None), HostilityType::Neutral);
    }

    #[test]
    fn retaliation_is_hostile_only_between_the_pair() {
        let neutral = Entity::from_raw_u32(1).unwrap();
        let shooter = Entity::from_raw_u32(2).unwrap();
        let bystander = Entity::from_raw_u32(3).unwrap();
        let answering = RetaliationTarget(Some(shooter));
        let party = |entity, allegiance, retaliation| HostilityParty {
            entity,
            allegiance,
            retaliation,
            civilization: None,
        };
        let n = party(neutral, Some(&Allegiance::Neutral), Some(&answering));

        assert_eq!(
            ship_hostility(n, party(shooter, Some(&Allegiance::Player), None)),
            HostilityType::Hostile
        );
        assert_eq!(
            ship_hostility(party(shooter, Some(&Allegiance::Player), None), n),
            HostilityType::Hostile,
            "the shooter sees the ship answering it as hostile"
        );
        assert_eq!(
            ship_hostility(party(bystander, Some(&Allegiance::Player), None), n),
            HostilityType::Neutral,
            "a Neutral answering someone else stays Neutral to a third ship"
        );
    }

    /// Two ships of civilizations that are Enemy with each other are hostile
    /// whatever their sides, even both Enemy (which reads Own) or both
    /// Neutral; a friendly or neutral pair keeps its sides' hostility, and a
    /// ship without a civilization relates by its side alone.
    #[test]
    fn hostile_civilizations_are_hostile_whatever_their_sides() {
        use crate::civilization::CivilizationId;

        let civ = |x| CivilizationId {
            world_seed: 3,
            node: [x, 0, 0],
        };
        let red = CivilizationHostility {
            civilization: civ(0),
            enemies: vec![civ(1)],
        };
        let blue = CivilizationHostility {
            civilization: civ(1),
            enemies: vec![civ(0)],
        };
        let green = CivilizationHostility {
            civilization: civ(2),
            enemies: vec![],
        };
        let party = |raw, allegiance, civilization| HostilityParty {
            entity: Entity::from_raw_u32(raw).unwrap(),
            allegiance: Some(allegiance),
            retaliation: None,
            civilization,
        };
        use Allegiance::*;

        for (a, b) in [(&Enemy, &Enemy), (&Neutral, &Neutral), (&Neutral, &Enemy)] {
            assert_eq!(
                ship_hostility(party(1, a, Some(&red)), party(2, b, Some(&blue))),
                HostilityType::Hostile,
                "{a:?} and {b:?} of hostile civilizations fight"
            );
        }
        assert_eq!(
            ship_hostility(party(1, &Enemy, Some(&red)), party(2, &Enemy, Some(&green))),
            HostilityType::Own,
            "a pair that is not Enemy keeps its sides' hostility"
        );
        assert_eq!(
            ship_hostility(
                party(1, &Neutral, Some(&red)),
                party(2, &Neutral, Some(&green))
            ),
            HostilityType::Neutral
        );
        assert_eq!(
            ship_hostility(
                party(1, &Player, Some(&red)),
                party(2, &Enemy, Some(&green))
            ),
            HostilityType::Hostile,
            "the civilization edge never calms a pair the sides make hostile"
        );
        assert_eq!(
            ship_hostility(party(1, &Enemy, Some(&red)), party(2, &Enemy, None)),
            HostilityType::Own,
            "a ship without a civilization relates by its side alone"
        );
    }
}
