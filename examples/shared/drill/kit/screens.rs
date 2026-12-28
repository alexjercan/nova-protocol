//! Runs, menus and the screens over a run.

use bevy::{prelude::*, ui::InteractionDisabled, ui_widgets::Activate};
use nova_protocol::{nova_interface::pane::InterfacePaneType, prelude::*};

use super::super::{encounter_range::the_player, DRILL_SEED};

/// The six start roles New Game offers.
pub const ROLES: [&str; 6] = [
    "base/industrial",
    "base/transport",
    "base/scavenger",
    "base/bounty_hunter",
    "base/military",
    "base/pirate",
];

/// Start New Game on `seed` as `role`, as the Create World modal does. With
/// `save`, on a save folder of its own.
pub fn new_game(world: &mut World, seed: u32, role: &str, save: bool) {
    let session = start_session(
        seed,
        role.into(),
        world.resource::<LoadedSectionPacks>(),
        world.resource::<GameStyles>(),
        world.resource::<GameItems>(),
        world.resource::<GameRecipes>(),
        world.resource::<GameResearchTree>(),
        world.resource::<GameCargoTables>(),
        world.resource::<RockDesigns>(),
    )
    .unwrap_or_else(|refusal| panic!("drill: seed {seed} as {role} refused: {refusal}"));
    if save {
        let root = nova_assets::storage::worlds_root().expect("drill: a worlds root");
        let name = format!(
            "Drill {}",
            world.resource::<Time<Real>>().elapsed().as_millis()
        );
        let (folder, lock) = create_world(&root, &name)
            .unwrap_or_else(|refusal| panic!("drill: no save folder: {refusal}"));
        world.insert_resource(WorldSaveSession::created(
            folder,
            lock,
            name,
            seed,
            session.role.clone(),
        ));
    }
    world.insert_resource(session);
    world.resource_mut::<NewGameScenario>().0 = None;
    *world.resource_mut::<GameMode>() = GameMode::NewGame;
    world
        .resource_mut::<NextState<GameStates>>()
        .set(GameStates::Playing);
}

/// Play the registered scenario `id`, as the scenario picker does.
pub fn play_scenario(world: &mut World, id: &str) {
    assert!(
        world.resource::<GameScenarios>().contains_key(id),
        "drill: no scenario '{id}' is registered"
    );
    world.resource_mut::<NewGameScenario>().0 = Some(id.to_string());
    *world.resource_mut::<GameMode>() = GameMode::NewGame;
    world
        .resource_mut::<NextState<GameStates>>()
        .set(GameStates::Playing);
}

/// Whether a run is in play, whatever screen covers it.
pub fn playing(world: &World) -> bool {
    *world.resource::<State<GameStates>>().get() == GameStates::Playing
}

/// Whether the main menu is up.
pub fn on_the_menu(world: &World) -> bool {
    *world.resource::<State<GameStates>>().get() == GameStates::MainMenu
}

/// Activate the visible, enabled button called `name`, as a click on it does.
pub fn press(world: &mut World, name: &str) -> bool {
    let found = world
        .query_filtered::<(Entity, &Name, &InheritedVisibility), Without<InteractionDisabled>>()
        .iter(world)
        .find(|(_, called, seen)| called.as_str() == name && seen.get())
        .map(|(entity, ..)| entity);
    let Some(entity) = found else {
        return false;
    };
    world.trigger(Activate { entity });
    true
}

/// Activate the visible button that reads `text`, as a click on it does. For
/// the buttons with no name of their own, such as the blips of the Map.
pub fn press_labelled(world: &mut World, text: &str) -> bool {
    let labels: Vec<Entity> = world
        .query::<(Entity, &Text, &InheritedVisibility)>()
        .iter(world)
        .filter(|(_, reads, seen)| reads.0 == text && seen.get())
        .map(|(entity, ..)| entity)
        .collect();
    for label in labels {
        let mut at = Some(label);
        while let Some(entity) = at {
            if world.get::<bevy::ui_widgets::Button>(entity).is_some() {
                world.trigger(Activate { entity });
                return true;
            }
            at = world.get::<ChildOf>(entity).map(ChildOf::parent);
        }
    }
    false
}

/// Put the run behind `screen`, or back in flight with `Unpaused`.
pub fn show(world: &mut World, screen: PauseStates) {
    if playing(world) {
        world
            .resource_mut::<NextState<PauseStates>>()
            .set_if_different(screen);
    }
}

/// Open the interface on `pane`, or switch to it, as a tab does: the shown pane
/// is left alone. Without a player there is none to open.
pub fn open_pane(world: &mut World, pane: InterfacePaneType) {
    if the_player(world).is_none() {
        return;
    }
    world.resource_mut::<InterfacePaneType>().set_if_neq(pane);
    show(world, PauseStates::Interface);
}

/// One press toward the main menu, by the way out the game offers now. Called
/// a few times a second until the menu is back.
pub fn leave_for_the_menu(world: &mut World) {
    if !playing(world) {
        return;
    }
    for way_out in [
        "Outcome Menu Button",
        "Start Failure Menu Button",
        "Back To Menu Button",
    ] {
        if press(world, way_out) {
            return;
        }
    }
    show(world, PauseStates::Paused);
}

/// Get a player back in flight after a death: the last save where the game
/// offers it, else the menu and a New Game. Called about once a second.
pub fn get_back_in_flight(world: &mut World, role: &str, save: bool) {
    if on_the_menu(world) {
        new_game(world, DRILL_SEED, role, save);
        return;
    }
    let over = world
        .get_resource::<CurrentOutcome>()
        .is_some_and(|outcome| outcome.0.is_some());
    if over && !press(world, "Outcome Primary Button") {
        press(world, "Outcome Menu Button");
    }
}
