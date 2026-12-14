//! Finding what a command names.
//!
//! Every id-bearing command shares one rule: an id either resolves to exactly
//! one thing, or the shell says so in the same words. An unknown id and an
//! ambiguous one are different failures and read differently.
//!
//! A ship-target command also takes [`PLAYER_ALIAS`] (`@player`), the hull
//! the player controls now, and [`LOCK_ALIAS`] (`@lock`), the hull that one's
//! travel lock is on. An alias is no id: every saved, docked or worker record
//! names a hull by its real id, and an answer echoes that id. A bare `player`
//! or `lock` is an ordinary id.
//!
//! Under [`PlayerScopedCommands`] every hull lookup here sees only the hulls
//! the player owns ([`OwnedHull`]). A hull the player does not own then reads
//! exactly as an id no hull has, so no answer confirms that it exists.

use bevy::{ecs::query::QueryFilter, prelude::*};
use nova_command::prelude::{CommandClass, CommandResult, PlayerScopedCommands};
use nova_events::prelude::{EntityId, LOCK_ALIAS, PLAYER_ALIAS};
use nova_gameplay::prelude::*;
use nova_scenario::prelude::live_ship_sections;
use nova_ship::prelude::TravelLock;

/// A command body that resolves an id before it can answer.
///
/// Both halves are finished answers, so `?` on a lookup ends the command with
/// the failure the player reads.
pub type Resolved = Result<CommandResult, CommandResult>;

/// The one answer the dispatcher returns for a [`Resolved`] body.
pub fn answered(resolved: Resolved) -> CommandResult {
    resolved.unwrap_or_else(|failure| failure)
}

/// What an id resolved to.
pub enum Found {
    /// Exactly one match.
    One(Entity),
    /// Nothing matched; the message lists what is available.
    Missing(String),
    /// Several matched; the message lists them.
    Ambiguous(String),
}

impl Found {
    /// The entity, or the failure as a result under this command's name.
    pub fn or_error(self, command: &str, class: CommandClass) -> Result<Entity, CommandResult> {
        match self {
            Found::One(entity) => Ok(entity),
            Found::Missing(detail) | Found::Ambiguous(detail) => {
                Err(CommandResult::error(command, Some(class), detail))
            }
        }
    }
}

/// A hull the player owns: the one it controls, a fleet escort, an owned
/// ship it does not fly, or an owned station. The set a scoped command may
/// name.
pub(crate) type OwnedHull = Or<(
    With<PlayerSpaceshipMarker>,
    With<PlayerFleetMarker>,
    With<OwnedShipMarker>,
    With<OwnedStationMarker>,
)>;

/// Whether commands answer only about what the player owns.
pub(crate) fn scoped(world: &World) -> bool {
    world.contains_resource::<PlayerScopedCommands>()
}

/// What a hull listing holds, as a miss and a count name it: `live`, or
/// `owned` under [`PlayerScopedCommands`].
pub fn hull_scope(world: &World) -> &'static str {
    if scoped(world) {
        "owned"
    } else {
        "live"
    }
}

/// Every live ship a command may name, as `(entity, id)`, sorted by id so
/// two listings of an unchanged world read the same. Only owned hulls under
/// [`PlayerScopedCommands`].
pub fn ships(world: &mut World) -> Vec<(Entity, String)> {
    if scoped(world) {
        roots::<(With<SpaceshipRootMarker>, OwnedHull)>(world)
    } else {
        roots::<With<SpaceshipRootMarker>>(world)
    }
}

/// Every root `F` matches, as `(entity, id)`, sorted by id.
fn roots<F: QueryFilter>(world: &mut World) -> Vec<(Entity, String)> {
    let mut query = world.query_filtered::<(Entity, &EntityId), F>();
    let mut found: Vec<(Entity, String)> = query
        .iter(world)
        .map(|(entity, id)| (entity, id.0.clone()))
        .collect();
    found.sort_by(|left, right| left.1.cmp(&right.1));
    found
}

/// The ship roots [`PLAYER_ALIAS`] reads: the hull the player controls. Tab
/// completion reads the same filter, so `section @player <TAB>` offers the
/// sections of the hull a command acts on.
pub(crate) type Controlled = (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>);

/// The one live ship with this id, or the hull [`PLAYER_ALIAS`] or
/// [`LOCK_ALIAS`] names. No real id is an alias: content lint refuses both.
pub fn ship(world: &mut World, id: &str) -> Found {
    match id {
        PLAYER_ALIAS => controlled(world),
        LOCK_ALIAS => match controlled(world) {
            Found::One(hull) => locked(world, hull),
            none => none,
        },
        _ => {
            let scope = hull_scope(world);
            resolve(ships(world), id, "ship", scope)
        }
    }
}

/// The hull the player controls.
fn controlled(world: &mut World) -> Found {
    let mut query = world.query_filtered::<Entity, Controlled>();
    let controlled: Vec<Entity> = query.iter(world).collect();
    match controlled[..] {
        [entity] => Found::One(entity),
        [] => Found::Missing(format!(
            "'{PLAYER_ALIAS}' names the hull you control, and you control none"
        )),
        _ => Found::Ambiguous(format!(
            "'{PLAYER_ALIAS}' names {} controlled hulls; the world is inconsistent",
            controlled.len()
        )),
    }
}

/// The hull a command may name that the travel lock of `hull` is on. A lock
/// may also hold a rock, a planet or a beacon, and those are no hull; under
/// [`PlayerScopedCommands`] a hull the player does not own reads the same.
fn locked(world: &mut World, hull: Entity) -> Found {
    let Some(target) = world.get::<TravelLock>(hull).and_then(|lock| lock.0) else {
        return Found::Missing(format!("'{LOCK_ALIAS}': you have no travel lock"));
    };
    if ships(world).iter().any(|(ship, _)| *ship == target) {
        Found::One(target)
    } else {
        let hull = if scoped(world) {
            "an owned hull"
        } else {
            "a live hull"
        };
        Found::Missing(format!("'{LOCK_ALIAS}': your travel lock is not on {hull}"))
    }
}

/// Every live station a command may name, as `(entity, id)`, sorted by id.
pub fn stations(world: &mut World) -> Vec<(Entity, String)> {
    let mut found = ships(world);
    found.retain(|(entity, _)| world.entity(*entity).contains::<StationMarker>());
    found
}

/// The one live station with this id, or the station [`PLAYER_ALIAS`] or
/// [`LOCK_ALIAS`] names.
pub fn station(world: &mut World, id: &str) -> Found {
    if [PLAYER_ALIAS, LOCK_ALIAS].contains(&id) {
        return match ship(world, id) {
            Found::One(entity) if !world.entity(entity).contains::<StationMarker>() => {
                Found::Missing(format!("'{id}' is a ship, not a station"))
            }
            found => found,
        };
    }
    let scope = hull_scope(world);
    resolve(stations(world), id, "station", scope)
}

/// The live ship a command with an optional target acts on: the hull the
/// player controls when none is typed.
pub fn target(world: &mut World, id: Option<&str>) -> Found {
    ship(world, id.unwrap_or(PLAYER_ALIAS))
}

/// The real id of the live ship `ship`, which an answer echoes in place of
/// an alias.
pub fn ship_id(world: &World, ship: Entity) -> String {
    world
        .entity(ship)
        .get::<EntityId>()
        .map_or_else(|| format!("{ship}"), |id| id.0.clone())
}

/// Every live section of one ship, as `(entity, id)`, in id order.
pub fn sections(world: &mut World, ship: Entity) -> Vec<(Entity, String)> {
    let mut found: Vec<(Entity, String)> = live_ship_sections(world, ship)
        .into_iter()
        .map(|section| {
            let id = world
                .entity(section)
                .get::<EntityId>()
                .map_or_else(|| format!("{section}"), |id| id.0.clone());
            (section, id)
        })
        .collect();
    found.sort_by(|left, right| left.1.cmp(&right.1));
    found
}

/// The one section of `ship` with this id.
///
/// A section id is unique to its hull, not to the field: two gunship hulls
/// both carry `pdc_aft_port`. The ship is therefore part of the address, and
/// this never has to answer "which one".
pub fn section(world: &mut World, ship: Entity, id: &str) -> Found {
    let ship_id = ship_id(world, ship);
    resolve(
        sections(world, ship),
        id,
        "section",
        &format!("on {ship_id}"),
    )
}

/// One id against a named candidate list. `scope` names where the list came
/// from, so a miss says which haystack was searched.
fn resolve(candidates: Vec<(Entity, String)>, id: &str, noun: &str, scope: &str) -> Found {
    let matched: Vec<Entity> = candidates
        .iter()
        .filter(|(_, name)| name == id)
        .map(|(entity, _)| *entity)
        .collect();
    match matched.len() {
        1 => Found::One(matched[0]),
        0 => {
            let known = names(&candidates);
            Found::Missing(if known.is_empty() {
                format!("no {noun} named '{id}' ({scope}: none are live)")
            } else {
                format!("no {noun} named '{id}' ({scope}: {known})")
            })
        }
        count => Found::Ambiguous(format!(
            "'{id}' names {count} {noun}s {scope}; the world is inconsistent"
        )),
    }
}

/// The candidate ids as one comma-separated line, deduplicated.
fn names(candidates: &[(Entity, String)]) -> String {
    let mut names: Vec<&str> = candidates.iter().map(|(_, name)| name.as_str()).collect();
    names.dedup();
    names.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two hulls carrying the same section id, which is the shape a scenario
    /// with two of one hull has: both spawns below mount a `pdc_aft_port`, so
    /// the lookup has to be addressed by ship.
    fn two_ships() -> (World, Entity, Entity) {
        let mut world = World::new();
        let mut ship = |id: &str, sections: &[&str]| {
            let ship = world
                .spawn((SpaceshipRootMarker, EntityId(id.to_string())))
                .id();
            for section in sections {
                world.spawn((
                    SectionMarker,
                    EntityId((*section).to_string()),
                    ChildOf(ship),
                ));
            }
            ship
        };
        let player = ship("interceptor", &["hull_front", "pdc_aft_port"]);
        let picket = ship("patrol_picket", &["pdc_aft_port"]);
        (world, player, picket)
    }

    /// A section id is unique to its hull, not to the field, so the ship is
    /// part of the address and the same id on two ships is not ambiguous.
    #[test]
    fn a_section_id_resolves_within_the_ship_that_holds_it() {
        let (mut world, player, picket) = two_ships();
        let found = |world: &mut World, ship, id| match section(world, ship, id) {
            Found::One(entity) => Some(entity),
            _ => None,
        };
        let mine = found(&mut world, player, "pdc_aft_port").expect("the player's turret");
        let theirs = found(&mut world, picket, "pdc_aft_port").expect("the picket's turret");
        assert_ne!(mine, theirs, "each ship answers with its own section");
    }

    /// `@lock` follows the controlled hull's travel lock and refuses a lock on
    /// no live hull. A hull called `lock` answers to its own id.
    #[test]
    fn the_lock_keyword_names_the_controlled_hulls_travel_target() {
        let (mut world, player, picket) = two_ships();
        let named_lock = world
            .spawn((SpaceshipRootMarker, EntityId("lock".to_string())))
            .id();
        let depot = world
            .spawn((
                SpaceshipRootMarker,
                StationMarker,
                EntityId("depot".to_string()),
            ))
            .id();
        let rock = world.spawn(EntityId("rock".to_string())).id();
        let missing = |found: Found| match found {
            Found::Missing(detail) => detail,
            Found::One(entity) => panic!("resolved to {entity}"),
            Found::Ambiguous(detail) => panic!("ambiguous: {detail}"),
        };
        let one = |found: Found| match found {
            Found::One(entity) => entity,
            Found::Missing(detail) | Found::Ambiguous(detail) => panic!("{detail}"),
        };

        world.entity_mut(picket).insert(TravelLock(Some(depot)));
        assert!(missing(ship(&mut world, LOCK_ALIAS)).contains("you control none"));

        world
            .entity_mut(player)
            .insert((PlayerSpaceshipMarker, TravelLock(None)));
        assert!(missing(ship(&mut world, LOCK_ALIAS)).contains("no travel lock"));
        assert_eq!(one(ship(&mut world, "lock")), named_lock);

        let lock = |world: &mut World, target| {
            world.entity_mut(player).insert(TravelLock(Some(target)));
        };
        lock(&mut world, picket);
        assert_eq!(one(ship(&mut world, LOCK_ALIAS)), picket);
        assert_eq!(one(ship(&mut world, PLAYER_ALIAS)), player);
        assert_eq!(one(ship(&mut world, "lock")), named_lock);
        assert!(missing(station(&mut world, LOCK_ALIAS)).contains("not a station"));
        lock(&mut world, depot);
        assert_eq!(one(station(&mut world, LOCK_ALIAS)), depot);

        lock(&mut world, rock);
        assert!(missing(ship(&mut world, LOCK_ALIAS)).contains("not on a live hull"));
        lock(&mut world, picket);
        world.despawn(picket);
        assert!(missing(ship(&mut world, LOCK_ALIAS)).contains("not on a live hull"));
    }

    /// A miss says which haystack was searched and what is in it, so the player
    /// can retype rather than guess.
    #[test]
    fn a_missing_id_names_the_scope_and_what_is_live() {
        let (mut world, player, _) = two_ships();
        let Found::Missing(detail) = section(&mut world, player, "pdc_dorsal") else {
            panic!("`pdc_dorsal` is not on the player ship");
        };
        assert!(detail.contains("on interceptor"), "{detail}");
        assert!(detail.contains("hull_front, pdc_aft_port"), "{detail}");

        let Found::Missing(detail) = ship(&mut world, "nobody") else {
            panic!("no ship is called `nobody`");
        };
        assert!(detail.contains("interceptor, patrol_picket"), "{detail}");
    }
}
