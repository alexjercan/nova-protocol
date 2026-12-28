//! The player's hands and purse: the command shell, the named actions, the
//! triggers, and the hull they fly.

use avian3d::prelude::Position;
use bevy::prelude::*;
use nova_command::prelude::{
    command_shell_specs, resolve_command_line, CommandOutcome, CommandResult, CommandStatus,
};
use nova_input::prelude::{dispatch, InputPhase};
use nova_protocol::prelude::*;
use nova_world::prelude::{CurrentSector, WorldConfig};

use super::super::{
    encounter_range::{body_wearing, open_space, park_off, park_player, the_player},
    Beat,
};

/// The keys a start hull binds its lances, tubes and first beam to.
const WEAPON_KEYS: [KeyCode; 3] = [KeyCode::KeyR, KeyCode::KeyF, KeyCode::KeyV];

/// Run `line` at the command shell.
fn run_line(world: &mut World, line: &str) -> CommandResult {
    match resolve_command_line(line, command_shell_specs()) {
        CommandOutcome::Answer(result) => *result,
        CommandOutcome::Invoke(invocation) => nova_console::prelude::execute(world, &invocation),
    }
}

/// Run `line` at the command shell and say whether it was accepted. A refusal
/// is logged and is not a failure: half of what a drill types is nonsense.
pub fn sh(world: &mut World, line: &str) -> bool {
    let result = run_line(world, line);
    let ok = result.status == CommandStatus::Ok;
    if !ok {
        debug!("drill: '{line}' was {:?}: {}", result.status, result.detail);
    }
    ok
}

/// Run `line` at the command shell and give back what it printed.
pub fn rows(world: &mut World, line: &str) -> Vec<String> {
    let result = run_line(world, line);
    result.rows.into_iter().map(|row| row.text).collect()
}

/// Drive the player action `name`. An action the registry does not know is a
/// typo in the drill, which would otherwise press nothing for five minutes.
fn act_on(world: &mut World, name: &str, phase: InputPhase) {
    if let Err(refusal) = dispatch::apply(world, name, phase) {
        panic!("drill: {refusal}");
    }
}

/// Press the player action `name` for this frame. Call it every frame to hold.
pub fn hold(world: &mut World, name: &str) {
    act_on(world, name, InputPhase::Press);
}

/// Let go of the player action `name`.
pub fn release(world: &mut World, name: &str) {
    act_on(world, name, InputPhase::Release);
}

/// Hold `name` while `down`, and let go of it on every frame it is not.
pub fn drive(world: &mut World, name: &str, down: bool) {
    act_on(
        world,
        name,
        if down {
            InputPhase::Press
        } else {
            InputPhase::Release
        },
    );
}

/// Tap the action `name`: down on every fourth frame, up on the rest, so each
/// press is a fresh edge.
pub fn tap(world: &mut World, name: &str, beat: Beat) {
    drive(world, name, beat.frame.is_multiple_of(4));
}

/// Hold the combat stance, and every trigger while `down`: the left mouse
/// button and the keys a start hull binds. The guns take a moment to deploy
/// after the stance comes up, so it stays up between two bursts.
/// [`hold_fire`] ends it.
pub fn shoot(world: &mut World, down: bool) {
    hold(world, "combat_stance");
    pull_the_triggers(world, down);
}

/// Let go of every trigger and lower the weapons.
pub fn hold_fire(world: &mut World) {
    release(world, "combat_stance");
    pull_the_triggers(world, false);
}

fn pull_the_triggers(world: &mut World, down: bool) {
    let mut mouse = world.resource_mut::<ButtonInput<MouseButton>>();
    if down {
        mouse.press(MouseButton::Left);
    } else {
        mouse.release(MouseButton::Left);
    }
    let mut keys = world.resource_mut::<ButtonInput<KeyCode>>();
    for key in WEAPON_KEYS {
        if down {
            keys.press(key);
        } else {
            keys.release(key);
        }
    }
}

/// Where the player's hull stands.
pub fn player_at(world: &World) -> Option<Meters3> {
    let player = the_player(world)?;
    world
        .get::<Position>(player)
        .map(|position| Meters3::from_engine(position.0))
}

/// Let go of the station the player is docked at, if any.
pub fn undock(world: &mut World) {
    if let Some(player) = the_player(world) {
        if world.get::<DockedShip>(player).is_some() {
            world.trigger(DockingReleaseRequest { entity: player });
        }
    }
}

/// Put the player `short` of the +X face of its sector, flying at that face at
/// `speed`: a flown crossing `short / speed` seconds later.
pub fn aim_at_the_next_sector(world: &mut World, short: Meters, speed: MetersPerSecond) {
    let Some(at) = player_at(world) else {
        return;
    };
    let edge = world
        .resource::<WorldConfig<NovaLayeredWorld>>()
        .sector_edge;
    let centre = world.resource::<CurrentSector>().0.centre(edge);
    let face = centre.get().x + edge.get() * 0.5 - short.get();
    park_player(
        world,
        Meters3(Vec3::new(face, at.get().y, at.get().z)),
        Vec3::X,
        speed,
    );
}

/// Undock, then stand in open space near here, when there is any.
pub fn go_to_open_space(world: &mut World) {
    undock(world);
    if let Some((at, heading)) = open_space(world) {
        park_player(world, at, heading, MetersPerSecond(0.0));
    }
}

/// The nearest station to the player: its root and its id.
pub fn nearest_station(world: &mut World) -> Option<(Entity, String)> {
    let own = player_at(world)?;
    world
        .query_filtered::<(Entity, &EntityId, &Position), With<StationMarker>>()
        .iter(world)
        .map(|(station, id, at)| {
            let far = Meters3::from_engine(at.0).distance(own).get();
            (far, station, id.0.clone())
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, station, id)| (station, id))
}

/// Put the player on a berth of the nearest station, by the shell's `dock`,
/// which refuses where no port is free.
pub fn dock_at_the_nearest_station(world: &mut World) {
    let settled = the_player(world).is_none_or(|player| world.get::<DockedShip>(player).is_some());
    if settled {
        return;
    }
    if let Some((_, id)) = nearest_station(world) {
        sh(world, "cheats enable");
        sh(world, &format!("dock @player {id}"));
    }
}

/// Hand the nearest station to the player, as a paid purchase leaves it.
pub fn own_the_nearest_station(world: &mut World) {
    if let Some((station, _)) = nearest_station(world) {
        world
            .entity_mut(station)
            .insert((OwnedStationMarker, Allegiance::Player));
    }
}

/// Set the player's balance.
pub fn set_credits(world: &mut World, credits: u32) {
    let purse = the_player(world).and_then(|player| world.get_mut::<ShipCredits>(player));
    if let Some(mut purse) = purse {
        purse.0 = credits;
    }
}

/// The ids of the sections the player's hull carries now, in id order.
pub fn section_ids(world: &mut World) -> Vec<String> {
    let Some(player) = the_player(world) else {
        return Vec::new();
    };
    let mut ids: Vec<String> = live_ship_sections(world, player)
        .into_iter()
        .filter_map(|section| world.get::<EntityId>(section).map(|id| id.0.clone()))
        .collect();
    ids.sort();
    ids
}

/// Destroy the player's ship the way a lost fight does.
pub fn destroy_the_player(world: &mut World) {
    let Some(player) = the_player(world) else {
        return;
    };
    if world.get::<StructuralCollapseMarker>(player).is_none() {
        world
            .entity_mut(player)
            .insert(StructuralCollapseMarker::default());
    }
}

/// Ask the director for the encounter `design`, as its own timer does.
pub fn fire_encounter(world: &mut World, design: &str) {
    if let Some(mut asked) = world.get_resource_mut::<Messages<EncounterFireCommand>>() {
        asked.write(EncounterFireCommand {
            design: design.into(),
        });
    }
}

/// Stand the player `distance` off the first body of the live encounter, when
/// there is one.
pub fn close_on_the_encounter(world: &mut World, distance: Meters) {
    let body = world
        .get_resource::<Encounters>()
        .and_then(|encounters| encounters.live.as_ref())
        .and_then(|live| live.bodies.first().cloned())
        .and_then(|id| body_wearing(world, &id));
    if let (Some(body), Some(_)) = (body, the_player(world)) {
        park_off(world, body, distance);
    }
}
