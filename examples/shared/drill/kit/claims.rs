//! What a drill claims, in the shape [`Drill::check`](super::super::Drill::check)
//! takes.

use bevy::prelude::*;
use nova_protocol::prelude::*;
use nova_world::prelude::SectorRoot;

use super::{super::Beat, count};

/// The cells one window holds: a 5 by 5 by 5 cube.
pub const WINDOW_CELLS: usize = 125;
/// How many nodes over its opening a settled screen may hold: notices, chips
/// and rows come and go. A screen left behind holds hundreds.
const NODE_SLACK: usize = 120;

/// The most UI nodes the opening act held.
#[derive(Resource, Default)]
struct OpeningNodes(usize);

/// `read`, as the pass or the failure that `holds` makes it.
pub fn claim(holds: bool, read: String) -> Result<String, String> {
    if holds {
        Ok(read)
    } else {
        Err(read)
    }
}

/// No hull, section, rock or wreck is left.
pub fn nothing_left(world: &mut World) -> Result<String, String> {
    let hulls = count::<With<SpaceshipRootMarker>>(world);
    let sections = count::<With<SectionMarker>>(world);
    let rocks = count::<With<AsteroidMarker>>(world);
    let wrecks = count::<With<ShipWreckFragmentMarker>>(world);
    claim(
        hulls + sections + rocks + wrecks == 0,
        format!("{hulls} hulls, {sections} sections, {rocks} rocks, {wrecks} wrecks"),
    )
}

/// No turret round is in the air.
pub fn no_round_flies(world: &mut World) -> Result<String, String> {
    let rounds = count::<With<TurretBulletProjectileMarker>>(world);
    claim(rounds == 0, format!("{rounds} rounds in the air"))
}

/// The player flies exactly one ship.
pub fn one_player_flies(world: &mut World) -> Result<String, String> {
    let players = count::<With<PlayerSpaceshipMarker>>(world);
    claim(players == 1, format!("{players} player ships"))
}

/// One window of sectors stands, and no cell is left over.
pub fn one_window_stands(world: &mut World) -> Result<String, String> {
    let live = count::<With<SectorRoot>>(world);
    claim(
        live == WINDOW_CELLS,
        format!("{live} live sectors, a window is {WINDOW_CELLS}"),
    )
}

/// The main menu is up and no player ship is left behind it.
pub fn the_menu_is_back(world: &mut World) -> Result<String, String> {
    let state = world.resource::<State<GameStates>>().get().clone();
    let players = count::<With<PlayerSpaceshipMarker>>(world);
    claim(
        state == GameStates::MainMenu && players == 0,
        format!("{state:?} with {players} player ships"),
    )
}

/// Remember the most UI nodes the opening act holds, for
/// [`the_nodes_came_back`].
pub fn watch_the_nodes(world: &mut World, beat: Beat) {
    if beat.every(1.0) {
        let nodes = standing_nodes(world);
        let mut opening = world.get_resource_or_init::<OpeningNodes>();
        opening.0 = opening.0.max(nodes);
    }
}

/// The UI is back to the size it opened with. The opening act has to run
/// [`watch_the_nodes`].
pub fn the_nodes_came_back(world: &mut World) -> Result<String, String> {
    let opening = world.resource::<OpeningNodes>().0;
    let nodes = standing_nodes(world);
    claim(
        nodes <= opening + NODE_SLACK,
        format!("{nodes} UI nodes, {opening} at the opening"),
    )
}

/// Every UI node but the ones the player's own acts leave behind on purpose:
/// the chip of a canister that still floats, which lives as long as the
/// canister, and the mark on a lesson that was opened, which stays for good. A
/// chip that outlived its canister is counted.
fn standing_nodes(world: &mut World) -> usize {
    let mut open: Vec<Entity> = world
        .query::<(Entity, &Name)>()
        .iter(world)
        .filter(|(_, name)| name.as_str().starts_with("Lesson Status: "))
        .map(|(mark, _)| mark)
        .collect();
    let layers: Vec<(Entity, Entity)> = world
        .query_filtered::<(Entity, &AnchoredChipTarget), With<CargoCanisterChipHudMarker>>()
        .iter(world)
        .map(|(layer, target)| (layer, **target))
        .collect();
    open.extend(
        layers
            .into_iter()
            .filter(|(_, canister)| world.get::<CargoCanister>(*canister).is_some())
            .map(|(layer, _)| layer),
    );
    let mut owned = 0;
    while let Some(at) = open.pop() {
        owned += usize::from(world.get::<Node>(at).is_some());
        open.extend(world.get::<Children>(at).into_iter().flatten().copied());
    }
    count::<With<Node>>(world) - owned
}
