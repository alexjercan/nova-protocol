//! The player view: what a player at the screen could know right now, as one
//! JSON object. The process channel's default answer.
//!
//! [`capture_player_view`] is an ALLOWLIST. Every block is built from a source
//! a player-facing surface reads - the Local map's contacts, the target
//! inset's lock lines, the HUD notice column, the beacon chips, the canister
//! chips, the edge arrows, the Sectors view - and nothing is copied out of the
//! raw [`capture_snapshot`](super::snapshot::capture_snapshot) and pruned. A
//! field that no surface shows is not in here, so a new raw field never leaks.
//!
//! ## References
//!
//! An entity reference is written the way the player can name it: the Map
//! contact code (`SELF`, `ENEMY-1`, `STN-2`, `JOB-1`), else a beacon's label,
//! else an own section's id, else `null`. A reference the player has no name
//! for (an enemy section, an inbound torpedo) is `null`: the view fails closed.
//!
//! ## Units
//!
//! Positions, rotations and velocities stay in the raw snapshot's engine-unit
//! vectors (one unit is 10 m), so aim and bearing math is the same for both.
//! A range is in meters as `range_m`, and a radius as `radius_m`. Text the HUD
//! prints (`lock.*.range`, `lock.*.closing`) is the HUD's own text.
//!
//! ## Blocks
//!
//! - `reason`, `scenario`, `game_state`. No world seed: that is diagnostics.
//! - `ui`, `mission`, `camera` - the raw snapshot's own blocks, unchanged.
//!   `ui.computer.scrollback` is the CRT's revealed rows while the modal is
//!   up.
//! - `pane` - the shown TAB pane while the interface is open on a pane the
//!   run shows, else `null`: `nova_interface::observe::observe_pane`, read
//!   off the pane's own last-built view model. Jobs, Inventory, Hull, Ships,
//!   Stations, Production, Research, Factions, Comms and Map carry their content;
//!   every other pane only its tabs and inputs.
//! - `ship` - the hull the player controls, or `null`: pose, velocities,
//!   health and its flags, weapons hot, capabilities, cargo, the locks, the
//!   autopilot, the radar gesture and the docking approach with references as
//!   names, and its own sections (id, class, health, alive, disabled, weapon).
//! - `contacts` - every Local map contact but the own ship: `code`, `name` as
//!   the map prints it, `kind`, `wreck`, `position`, `range_m`, `radius_m`
//!   (the size the map frames a pick by) and `closing_mps` (the signed speed
//!   the map's detail panel shows; `null` without two velocities).
//! - `lock` - `combat` and `travel`, each as the target inset's lock lines
//!   would read it: `code`, `name`, `status`, `hull` (combat only), `range`,
//!   `closing`, `timer`; `null` for an empty slot.
//! - `notices` - the HUD notice column, oldest first.
//! - `beacons` - every nav beacon the HUD chips: `label`, `position`.
//! - `canisters` - only the canisters in the reach of a player intake, the
//!   rule the canister chips show by: `position`, `range_m`, `stacks`.
//! - `ordnance` - only the committed torpedoes hostile to the player, the rule
//!   the edge arrows track by: `kind`, `position`, `range_m`.
//! - `chart` - the Sectors view: visited `cells` with their class, and found
//!   `stations` with their chart code, name and cell. Found wrecks are not
//!   drawn there, so they are not here.
//!
//! Lists sort by a value key ([`ordered`]), as in the raw snapshot.

/// Glob-import surface for the player view.
pub mod prelude {
    pub use super::capture_player_view;
}

use std::collections::HashMap;

use avian3d::prelude::{AngularVelocity, LinearVelocity};
use bevy::{ecs::system::RunSystemOnce, prelude::*};
use nova_events::units::prelude::{Meters, MetersPerSecond};
use nova_gameplay::{
    prelude::{
        BeaconLabel, BeaconMarker, CargoCanister, CargoCanisterRuntimeId, Chart, DefeatedMarker,
        DominantWell, Health, HealthZeroMarker, IntegrityDisabledMarker, NeutralizedMarker,
        PlayerSpaceshipMarker, SectionClass, SectionMarker, SpaceshipRootMarker,
    },
    GameStates,
};
use nova_hud::prelude::{
    hud_notice_texts, sight_closing_speed, HostileTorpedoes, InsetSlotType, LockLines,
    PlayerLockLines, SectorVisitType,
};
use nova_interface::map::prelude::{chart_station_name, MapContactKind, MapContacts};
use nova_scenario::prelude::CurrentScenario;
use nova_ship::prelude::{
    CargoPickupReadiness, CombatLock, StructuralCollapseMarker, TravelLock, WeaponsHot,
};

use super::snapshot::{
    autopilot_record, camera_block, capabilities, cargo_record, docking_pairs, docking_record,
    health, label, mission_block, name_of, num, ordered, quat, radar_record, ui_block, vec3,
    weapon,
};

/// One Local map contact as the view reads it.
struct Contact {
    entity: Entity,
    kind: MapContactKind,
    code: String,
    name: String,
    position: Vec3,
    range: f32,
    radius: Option<f32>,
    wreck: bool,
}

/// Serialize what the player can know as one object. Pure apart from the
/// query state bevy builds to read the world.
///
/// # Panics
///
/// If the world lacks the resources the Map pane reads (`Jobs`, `Chart`):
/// a world without them has no Local map to read contacts from.
pub fn capture_player_view(world: &mut World, reason: &str) -> serde_json::Value {
    let scenario = world
        .get_resource::<CurrentScenario>()
        .and_then(|current| current.0.as_ref().map(|config| config.id.clone()));
    let game_state = world
        .get_resource::<State<GameStates>>()
        .map(|state| format!("{:?}", state.get()));

    let contacts: Vec<Contact> = world
        .run_system_once(|contacts: MapContacts| {
            contacts
                .collect()
                .into_iter()
                .map(|contact| Contact {
                    entity: contact.entity,
                    kind: contact.kind,
                    code: contact.code.clone(),
                    name: contact.name.to_string(),
                    position: contact.world_pos,
                    range: contact.range,
                    radius: contacts.radius_of(contact.entity),
                    wreck: contact.wreck(),
                })
                .collect::<Vec<_>>()
        })
        .expect("the player view reads the Local map's contacts");
    let (combat, travel) = world
        .run_system_once(|locks: PlayerLockLines| {
            (
                locks.lines(InsetSlotType::Combat),
                locks.lines(InsetSlotType::Travel),
            )
        })
        .expect("the player view reads the target inset's lock lines");
    let torpedoes = world
        .run_system_once(|torpedoes: HostileTorpedoes| torpedoes.entities())
        .expect("the player view reads the edge arrows' torpedoes");
    let docking = world.run_system_once(docking_pairs).unwrap_or_default();
    let ui = ui_block(world);
    let pane = serde_json::to_value(nova_interface::observe::observe_pane(world))
        .expect("the pane view serializes");
    let camera = camera_block(world);

    let world: &World = world;
    let player = world
        .try_query_filtered::<Entity, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>()
        .and_then(|mut query| query.iter(world).next());
    let codes: HashMap<Entity, String> = contacts
        .iter()
        .map(|contact| (contact.entity, contact.code.clone()))
        .collect();
    let namer = |world: &World, entity: Entity| player_name(world, entity, player, &codes);
    let origin = player
        .and_then(|player| world.get::<Transform>(player))
        .map(|transform| transform.translation);
    let range_m =
        |at: Vec3| origin.map(|origin| num(Meters::from_engine(origin.distance(at)).get()));

    let ship = player.map_or(serde_json::Value::Null, |player| {
        let name = contacts
            .iter()
            .find(|contact| contact.kind == MapContactKind::OwnShip)
            .map(|contact| contact.name.clone());
        ship_record(world, player, name, docking.get(&player), &namer)
    });
    let player_velocity = player.and_then(|player| world.get::<LinearVelocity>(player));
    let contact_records = ordered(
        contacts
            .iter()
            .filter(|contact| contact.kind != MapContactKind::OwnShip)
            .map(|contact| {
                let closing = origin
                    .zip(player_velocity)
                    .zip(world.get::<LinearVelocity>(contact.entity))
                    .and_then(|((origin, own), theirs)| {
                        sight_closing_speed(origin, own.0, contact.position, theirs.0)
                    })
                    .map(|closing| num(MetersPerSecond::from_engine(closing).get()));
                let record = serde_json::json!({
                    "code": contact.code,
                    "name": contact.name,
                    "kind": kind_word(contact.kind),
                    "wreck": contact.wreck,
                    "position": vec3(contact.position),
                    "range_m": num(Meters::from_engine(contact.range).get()),
                    "radius_m": contact.radius.map(|radius| num(Meters::from_engine(radius).get())),
                    "closing_mps": closing,
                });
                (contact.code.clone(), record)
            })
            .collect(),
    );
    let lock = serde_json::json!({
        "combat": combat.map(|(target, lines)| lock_record(world, target, &lines, &namer)),
        "travel": travel.map(|(target, lines)| lock_record(world, target, &lines, &namer)),
    });

    let mut q_beacons =
        world.try_query_filtered::<(&Transform, Option<&BeaconLabel>), With<BeaconMarker>>();
    let beacons = ordered(
        q_beacons
            .as_mut()
            .map(|query| {
                query
                    .iter(world)
                    .map(|(transform, label)| {
                        let label = label.map(|label| label.0.clone());
                        let record = serde_json::json!({
                            "label": label,
                            "position": vec3(transform.translation),
                        });
                        (label.unwrap_or_default(), record)
                    })
                    .collect()
            })
            .unwrap_or_default(),
    );

    let mut in_reach: Vec<Entity> = world
        .get_resource::<CargoPickupReadiness>()
        .map(|readiness| {
            readiness
                .pairs
                .iter()
                .filter(|pair| pair.in_reach && Some(pair.ship) == player)
                .map(|pair| pair.canister)
                .collect()
        })
        .unwrap_or_default();
    in_reach.sort_unstable();
    in_reach.dedup();
    let mut canisters: Vec<(u64, serde_json::Value)> = in_reach
        .into_iter()
        .filter_map(|entity| {
            let canister = world.get::<CargoCanister>(entity)?;
            let id = world.get::<CargoCanisterRuntimeId>(entity)?.0;
            let position = world.get::<Transform>(entity)?.translation;
            let record = serde_json::json!({
                "position": vec3(position),
                "range_m": range_m(position),
                "stacks": canister
                    .stacks()
                    .map(|(item, count)| serde_json::json!({ "item": item.as_str(), "count": count }))
                    .collect::<Vec<_>>(),
            });
            Some((id, record))
        })
        .collect();
    canisters.sort_by_key(|(id, _)| *id);
    let canisters: Vec<serde_json::Value> =
        canisters.into_iter().map(|(_, record)| record).collect();

    let ordnance = ordered(
        torpedoes
            .into_iter()
            .filter_map(|torpedo| {
                let position = world.get::<Transform>(torpedo)?.translation;
                let record = serde_json::json!({
                    "kind": "torpedo",
                    "position": vec3(position),
                    "range_m": range_m(position),
                });
                Some((String::new(), record))
            })
            .collect(),
    );

    serde_json::json!({
        "reason": reason,
        "scenario": scenario,
        "game_state": game_state,
        "ui": ui,
        "pane": pane,
        "mission": mission_block(world),
        "camera": camera,
        "ship": ship,
        "contacts": contact_records,
        "lock": lock,
        "notices": hud_notice_texts(world),
        "beacons": beacons,
        "canisters": canisters,
        "ordnance": ordnance,
        "chart": chart_block(world),
    })
}

/// How the player names `entity`: its Map contact code, else a beacon's
/// label, else an own section's id, else `null`.
fn player_name(
    world: &World,
    entity: Entity,
    player: Option<Entity>,
    codes: &HashMap<Entity, String>,
) -> serde_json::Value {
    if let Some(code) = codes.get(&entity) {
        return serde_json::Value::String(code.clone());
    }
    if let Some(beacon) = world.get::<BeaconLabel>(entity) {
        return serde_json::Value::String(beacon.0.clone());
    }
    let own_section = world.get::<SectionMarker>(entity).is_some()
        && world
            .get::<ChildOf>(entity)
            .is_some_and(|parent| Some(parent.parent()) == player);
    if own_section {
        return label(world, entity);
    }
    serde_json::Value::Null
}

/// The lowercase word for a contact kind.
fn kind_word(kind: MapContactKind) -> &'static str {
    match kind {
        MapContactKind::OwnShip => "self",
        MapContactKind::Ally => "ally",
        MapContactKind::Enemy => "enemy",
        MapContactKind::Objective => "objective",
        MapContactKind::Terrain => "terrain",
        MapContactKind::Neutral => "neutral",
        MapContactKind::Planet => "planet",
    }
}

/// The hull the player controls. `name` is the map's name for `SELF`.
fn ship_record(
    world: &World,
    entity: Entity,
    name: Option<String>,
    pair: Option<&nova_ship::prelude::DockingPair>,
    namer: &dyn Fn(&World, Entity) -> serde_json::Value,
) -> serde_json::Value {
    let transform = world.get::<Transform>(entity).copied().unwrap_or_default();
    let sections = ordered(
        world
            .get::<Children>(entity)
            .map(|children| {
                children
                    .iter()
                    .filter(|child| world.get::<SectionMarker>(*child).is_some())
                    .map(|child| {
                        let class = world.get::<SectionClass>(child);
                        let id = label(world, child);
                        let record = serde_json::json!({
                            "id": id,
                            "class": class.map(|class| format!("{class:?}")),
                            "health": health(world.get::<Health>(child)),
                            "alive": world.get::<HealthZeroMarker>(child).is_none(),
                            "disabled": world.get::<IntegrityDisabledMarker>(child).is_some(),
                            "weapon": weapon(world, child, class, namer),
                        });
                        (id.as_str().unwrap_or_default().to_string(), record)
                    })
                    .collect()
            })
            .unwrap_or_default(),
    );
    serde_json::json!({
        "id": label(world, entity),
        "name": name,
        "position": vec3(transform.translation),
        "rotation": quat(transform.rotation),
        "linear_velocity": world.get::<LinearVelocity>(entity).map(|v| vec3(v.0)),
        "angular_velocity": world.get::<AngularVelocity>(entity).map(|v| vec3(v.0)),
        "health": health(world.get::<Health>(entity)),
        "collapsing": world.get::<StructuralCollapseMarker>(entity).is_some(),
        "defeated": world.get::<DefeatedMarker>(entity).is_some(),
        "neutralized": world.get::<NeutralizedMarker>(entity).is_some(),
        "weapons_hot": world.get::<WeaponsHot>(entity).map(|hot| hot.0),
        "capabilities": capabilities(world, entity),
        "cargo": cargo_record(world, entity),
        "travel_lock": name_of(world, world.get::<TravelLock>(entity).and_then(|lock| lock.0), namer),
        "combat_lock": name_of(world, world.get::<CombatLock>(entity).and_then(|lock| lock.0), namer),
        "gravity_well": name_of(world, world.get::<DominantWell>(entity).map(|well| well.0), namer),
        "autopilot": autopilot_record(world, entity, namer),
        "radar": radar_record(world, entity, namer),
        "docking": docking_record(world, entity, pair, namer),
        "sections": sections,
    })
}

/// One lock slot as the inset's lock lines read it.
fn lock_record(
    world: &World,
    target: Entity,
    lines: &LockLines,
    namer: &dyn Fn(&World, Entity) -> serde_json::Value,
) -> serde_json::Value {
    serde_json::json!({
        "code": namer(world, target),
        "name": lines.name,
        "status": lines.status.map(|status| status.word()),
        "hull": lines.hull.map(num),
        "range": lines.range,
        "closing": lines.closing,
        "timer": lines.timer.map(|timer| format!("{} {}", timer.label(), timer.value())),
    })
}

/// The Sectors view: visited cells in coordinate order with their class, and
/// found stations in found order with their chart code, the name the chart
/// knows (`null` for none) and their cell. Empty without a chart.
fn chart_block(world: &World) -> serde_json::Value {
    let Some(chart) = world.get_resource::<Chart>() else {
        return serde_json::json!({ "cells": [], "stations": [] });
    };
    let cells: Vec<serde_json::Value> = chart
        .visited()
        .map(|(coord, cell)| {
            serde_json::json!({
                "cell": [coord.x, coord.y, coord.z],
                "class": SectorVisitType::of(cell.planetoids, &cell.clusters).label(),
            })
        })
        .collect();
    let stations: Vec<serde_json::Value> = chart
        .stations()
        .iter()
        .map(|station| {
            serde_json::json!({
                "code": chart.station_code(&station.id),
                "name": chart_station_name(station).map(|name| name.to_string()),
                "cell": [station.id.origin.x, station.id.origin.y, station.id.origin.z],
            })
        })
        .collect();
    serde_json::json!({ "cells": cells, "stations": stations })
}

#[cfg(test)]
mod tests {
    use bevy::diagnostic::FrameCount;
    use nova_events::prelude::EntityId;
    use nova_gameplay::{
        prelude::{Allegiance, Jobs},
        test_support::test_items,
    };
    use nova_interface::map::prelude::assign_map_contact_codes;

    use super::*;
    use crate::capabilities::snapshot::capture_snapshot;

    /// A controlled player hull locked on an enemy whose scenario id, section
    /// id and hit points the raw snapshot prints. The map mints the codes the
    /// way the Map pane's system does.
    fn locked_on_an_enemy() -> World {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.init_resource::<FrameCount>();
        app.insert_resource(test_items());
        app.init_resource::<Jobs>();
        app.init_resource::<Chart>();
        let world = app.world_mut();
        let enemy = world
            .spawn((
                SpaceshipRootMarker,
                EntityId::new("raider_zx9"),
                Name::new("Raider"),
                Allegiance::Enemy,
                Transform::from_xyz(0.0, 0.0, -300.0),
                GlobalTransform::from_xyz(0.0, 0.0, -300.0),
                Health {
                    current: 613.25,
                    max: 701.5,
                },
            ))
            .id();
        world.spawn((
            SectionMarker,
            SectionClass::Turret,
            EntityId::new("raider_zx9_gun_q7"),
            Health {
                current: 41.75,
                max: 41.75,
            },
            ChildOf(enemy),
        ));
        let player = world
            .spawn((
                SpaceshipRootMarker,
                PlayerSpaceshipMarker,
                EntityId::new("player"),
                Name::new("Cutter"),
                Allegiance::Player,
                Transform::default(),
                GlobalTransform::default(),
                CombatLock(Some(enemy)),
                TravelLock(None),
            ))
            .id();
        world.spawn((
            SectionMarker,
            SectionClass::Turret,
            EntityId::new("player_turret"),
            ChildOf(player),
        ));
        world.run_system_once(assign_map_contact_codes).unwrap();
        app.update();
        std::mem::take(app.world_mut())
    }

    /// The raw snapshot names the enemy by its scenario id, its section by
    /// its id and its hull by hit points. The player view names it only by
    /// the code the Local map plots it with, and shows its hull only as the
    /// lock line's share.
    #[test]
    fn the_player_view_names_an_enemy_only_by_its_map_code() {
        let mut world = locked_on_an_enemy();
        let raw = capture_snapshot(&mut world, "test").to_string();
        for leak in ["raider_zx9", "raider_zx9_gun_q7", "613.25", "41.75"] {
            assert!(raw.contains(leak), "the raw snapshot prints {leak}");
        }

        let view = capture_player_view(&mut world, "test");
        let text = view.to_string();
        for leak in ["raider_zx9", "613.25", "701.5", "41.75"] {
            assert!(!text.contains(leak), "the player view leaks {leak}: {text}");
        }

        let mapped: Vec<String> = world
            .run_system_once(|contacts: MapContacts| {
                contacts
                    .collect()
                    .into_iter()
                    .filter(|contact| contact.kind != MapContactKind::OwnShip)
                    .map(|contact| contact.code)
                    .collect::<Vec<_>>()
            })
            .unwrap();
        let listed: Vec<&str> = view["contacts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|contact| contact["code"].as_str().unwrap())
            .collect();
        assert_eq!(listed, mapped);
        assert_eq!(listed, ["ENEMY-1"]);
        assert_eq!(view["contacts"][0]["kind"], "enemy");
        assert_eq!(view["contacts"][0]["range_m"], 3000.0);
        assert_eq!(view["ship"]["combat_lock"], "ENEMY-1");
        assert_eq!(view["lock"]["combat"]["code"], "ENEMY-1");
        assert_eq!(view["lock"]["combat"]["status"], "ENEMY");
        assert_eq!(view["lock"]["combat"]["hull"], num(613.25 / 701.5));
        assert_eq!(view["ship"]["sections"][0]["id"], "player_turret");
    }
}
