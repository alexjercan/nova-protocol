//! The keybind hint surface: which flight verbs are available right now and
//! what key each is bound to, resolved from the live rig for the HUD.

use std::ops::Deref;

use avian3d::prelude::LinearVelocity;
use bevy::{ecs::system::SystemParam, prelude::*};
use bevy_enhanced_input::prelude::*;
use nova_gameplay::prelude::*;
use nova_input::prelude::*;

use super::{
    flight_rig::{
        AutopilotStopInput, FlightBurnInput, RcsModifierInput, RollLeftInput, RollRightInput,
    },
    weapons::{
        SpaceshipMiningInputBinding, SpaceshipRailgunInputBinding, SpaceshipTorpedoInputBinding,
        SpaceshipTurretInputBinding,
    },
};
use crate::{
    flight::{
        ship_capabilities, ship_has_attitude_authority, LiveFlightComputers, ShipCapabilityQuery,
    },
    input::taught_keys::{section_key, taught_keys},
    prelude::*,
};

/// One flight verb's hint state, for the keybind-hint HUD.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
pub struct VerbHint {
    /// The verb's keycap label ("X", "G"...), read from the LIVE bindings
    /// table; empty until the flight rig exists.
    pub key: String,
    /// The label of the button held first when the verb is a two-button chord
    /// on the device pressed last: `Pad Left Thumb` for DOCK on a gamepad,
    /// where [`key`](Self::key) is then the second button. `None` for a verb
    /// one button answers.
    pub modifier: Option<String>,
    /// The second key of a verb split over two keys, drawn after
    /// [`key`](Self::key): `E` beside ROLL's `Q`, one key for each way.
    /// `None` for a verb one key answers.
    pub pair: Option<String>,
    /// Whether the verb applies to the situation, so the dock draws its chip:
    /// a GOTO with a lock to fly to, a DOCK with a port in reach, a FIRE with
    /// the weapons hot. A shown verb may still be unavailable (the chip draws
    /// dim); a verb that is not shown leaves the row.
    pub shown: bool,
    /// Whether pressing the key right now would do something.
    pub available: bool,
    /// The world entity the verb would act on (the aim lock for GOTO, the
    /// dominant well for ORBIT), for hints anchored on the object itself.
    pub anchor: Option<Entity>,
}

/// Which of its two verbs the STOP chip stands for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum StopVerbType {
    /// Flip retrograde and burn to rest.
    #[default]
    Stop,
    /// Match the travel lock's velocity on the RCS: the RCS modifier is held.
    Match,
}

/// Optional playtest flag (adversarial round NIT): deny the fire PRESS while
/// the radar search is held, so sweeping with the trigger down cannot rake
/// bystanders. Off by default - manual gunnery during a search is a player
/// freedom until playtest says otherwise.
pub(super) const HOLD_FIRE_DURING_RADAR: bool = false;

/// The player's currently available flight verbs, resolved every frame by
/// `update_flight_verb_hints` - computed here, where the verbs and their
/// (private) input actions live; the HUD renders it dumb. Labels follow the
/// device the player pressed last ([`InputDeviceType`]).
#[derive(Resource, Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(Resource)]
pub struct FlightVerbHints {
    /// The INTERFACE verb hint (open the interface), labelled off
    /// `interface_toggle`; shown and available while the flight rig exists.
    pub interface: VerbHint,
    /// The LOOK verb hint (turn the ship, or the view), labelled off
    /// `camera_rotate`. Never shown by itself: only a level that lists its
    /// keys draws it.
    pub look: VerbHint,
    /// The FREE LOOK verb hint (look around without turning the ship),
    /// labelled off `free_look`. Never shown by itself, like
    /// [`look`](Self::look).
    pub free_look: VerbHint,
    /// Whether free look is held, so its chip paints hot.
    pub free_look_held: bool,
    /// The DRIVE verb hint (the thruster burn), drawn as THRUST, labelled
    /// off `main_drive`, on the desk Space first when it holds Space;
    /// available while a live thruster answers it and the hull flies.
    pub drive: VerbHint,
    /// Whether the thruster burn is held, so the DRIVE chip paints hot.
    pub drive_held: bool,
    /// The ROLL verb hint: `roll_left` is the key and `roll_right` the
    /// [`pair`](VerbHint::pair). Available while the player steers the hull
    /// by hand, the same gate the roll writer reads.
    pub roll: VerbHint,
    /// Whether a roll key is held, so the ROLL chip paints hot.
    pub roll_held: bool,
    /// The hint for what the STOP key does now (flip retrograde and burn to
    /// rest). While the RCS modifier is held ([`rcs_held`](Self::rcs_held))
    /// over a travel lock it is the MATCH chord's hint, gated like the chord.
    /// With no lock the chord is plain STOP.
    pub stop: VerbHint,
    /// The word the STOP chip reads, named by the press and nothing else:
    /// MATCH while the RCS modifier is held over a travel lock, else STOP. A flying match does
    /// not change it, because the plain key then brakes.
    pub stop_verb: StopVerbType,
    /// Whether the maneuver the chip's word names is flying now, so the same
    /// press disengages it and the chip paints hot. STOP word: the engaged
    /// action is `Stop`. MATCH word: the engaged action is `MatchTarget`.
    pub stop_flying: bool,
    /// Whether the RCS modifier is held, so the RCS chip paints hot.
    pub rcs_held: bool,
    /// The GOTO verb hint (fly to the current nav lock).
    pub goto: VerbHint,
    /// The ORBIT verb hint (park into orbit around a gravity well).
    pub orbit: VerbHint,
    /// The CANCEL verb hint (disengage the autopilot, resume manual).
    pub cancel: VerbHint,
    /// The radar gesture (hold = radar, tap = clear), labelled off
    /// `radar_hold`; available while the computer grants Lock.
    pub radar: VerbHint,
    /// The DOCK verb hint (capture the locked ship with a docking port).
    /// Available only while a port pair on the two hulls would actually be
    /// accepted right now, so the chip is the offer and not an invitation to
    /// press a key that refuses.
    pub dock: VerbHint,
    /// The RCS fine-adjust modifier, labelled off `rcs_modifier`; available
    /// while the computer grants the `Rcs` verb, so the row shows only where
    /// RCS is enabled - the same opt-out the mainline campaign uses while RCS
    /// is off pending rework.
    pub rcs: VerbHint,
    /// The HELM verb hint (take or hand back a docked pair's helm), labelled
    /// off `dock_helm`; available only while docked, and only to hand the
    /// helm back while the pair has a [`helm_fault`](Self::helm_fault).
    pub helm: VerbHint,
    /// Whether the player holds its docked pair's helm, so the HELM chip
    /// paints hot: pressing it hands the helm back.
    pub helm_held: bool,
    /// Whether the docked pair cannot be measured
    /// ([`DockingConnection::measurement_fault`]), so HELM refuses to take
    /// it. The HELM chip stays on the dock, dark, under the speed chip's
    /// danger-toned `DK`, unless the player holds the helm and can still hand
    /// it back.
    pub helm_fault: bool,
    /// Whether a living station holds the docked pair's helm
    /// ([`DockedHelmType::Station`]), so HELM is refused outright. The HELM
    /// chip stays on the dock, dark, under the speed chip's quiet `DK`.
    pub helm_station: bool,
    /// The line the HUD posts once as a notice when the travel lock settles
    /// on a station that refuses a dock ([`DockRefusalType`]), naming the
    /// station: `<NAME> REFUSES DOCKING` for a living Enemy or hostile
    /// station, `<NAME> DOCK OCCUPIED` for one already holding its
    /// connection. `None` while the
    /// lock is clear, on a ship, or on a station that admits; a ship's
    /// refusal keeps the dark chip it always had.
    pub dock_refusal: Option<String>,
    /// The MINE verb hint (hold a mining emitter out), keyed off the first
    /// mining section's own [`SpaceshipMiningInputBinding`]; shown while the
    /// ship carries a bound mining section.
    pub mine: VerbHint,
    /// The AIM verb hint (raise the weapons), labelled off `combat_stance`;
    /// shown while the ship carries a turret, torpedo bay or railgun.
    pub aim: VerbHint,
    /// The FIRE verb hint, keyed off the first turret's own
    /// [`SpaceshipTurretInputBinding`]; shown while the weapons are hot and a
    /// turret holds a binding.
    pub fire: VerbHint,
    /// The TORPEDO verb hint, keyed off the first torpedo bay's own
    /// [`SpaceshipTorpedoInputBinding`]; shown on the same terms as FIRE.
    pub torpedo: VerbHint,
    /// The RAILGUN verb hint, keyed off the first railgun's own
    /// [`SpaceshipRailgunInputBinding`]; shown on the same terms as FIRE.
    pub railgun: VerbHint,
    /// Whether any maneuver is engaged right now - explicit, so consumers
    /// (the GOTO cue hides mid-maneuver) do not have to proxy it through
    /// another verb's availability.
    pub engaged: bool,
}

/// The player ship's sections the situational and weapon chips read: which
/// kinds the hull carries, the key each section binds, the docking ports a
/// travel lock may carry, the weapons safety and the held main drive.
#[derive(SystemParam)]
pub(super) struct SectionHintQuery<'w, 's> {
    turrets: Query<
        'w,
        's,
        (
            &'static ChildOf,
            Option<&'static SpaceshipTurretInputBinding>,
        ),
        With<TurretSectionMarker>,
    >,
    torpedoes: Query<
        'w,
        's,
        (
            &'static ChildOf,
            Option<&'static SpaceshipTorpedoInputBinding>,
        ),
        With<TorpedoSectionMarker>,
    >,
    railguns: Query<
        'w,
        's,
        (
            &'static ChildOf,
            Option<&'static SpaceshipRailgunInputBinding>,
        ),
        With<RailgunSectionMarker>,
    >,
    miners: Query<
        'w,
        's,
        (
            &'static ChildOf,
            Option<&'static SpaceshipMiningInputBinding>,
        ),
        With<MiningSectionMarker>,
    >,
    /// Live docking ports, held or free: a lock on a hull that carries one
    /// is a DOCK the gates may still refuse, which is the dim chip.
    docking: Query<
        'w,
        's,
        &'static ChildOf,
        (With<DockingSectionMarker>, Without<SectionInactiveMarker>),
    >,
    hot: Query<'w, 's, &'static WeaponsHot>,
    burn: Query<'w, 's, &'static TriggerState, With<Action<FlightBurnInput>>>,
    roll_left: Query<'w, 's, &'static TriggerState, With<Action<RollLeftInput>>>,
    roll_right: Query<'w, 's, &'static TriggerState, With<Action<RollRightInput>>>,
}

/// Whether `ship` carries a section of the kind, and the keycap of the first
/// one that holds a binding.
fn section_hint<'a, B: Deref<Target = Vec<InputSource>> + 'a>(
    sections: impl Iterator<Item = (&'a ChildOf, Option<&'a B>)>,
    ship: Option<Entity>,
    device: InputDeviceType,
) -> (bool, Option<String>) {
    let mut carried = false;
    let mut key = None;
    for (&ChildOf(parent), binding) in sections {
        if Some(parent) != ship {
            continue;
        }
        carried = true;
        if key.is_none() {
            key = binding.and_then(|binding| section_key(binding, device));
        }
    }
    (carried, key)
}

/// The HUD notice line for a station's refusal, or `None` for a ship's, which
/// stays a dark chip: a ship under fire is a situation the player can read off the
/// world, a station's side is not.
pub fn dock_refusal_line(name: &str, refusal: DockRefusalType) -> Option<String> {
    match refusal {
        DockRefusalType::Combat => None,
        DockRefusalType::EnemyStation | DockRefusalType::HostileStation => {
            Some(format!("{name} REFUSES DOCKING"))
        }
        DockRefusalType::StationOccupied => Some(format!("{name} DOCK OCCUPIED")),
    }
}

/// Resolve the verb hints from the live world: availability from the same
/// state the input observers AND the autopilot gate on (lock, dominant
/// well, engagement, and the hardware a command needs - a live flight
/// computer plus at least one live engine, or for a station's STOP the
/// computer alone), labels from the LIVE bindings table so a rebind cannot
/// desync the hints. A lit hint says the command has its hardware, not that
/// it succeeds in the current gravity: no hint checks the RCS gravity
/// authority.
#[expect(clippy::type_complexity, reason = "one query per private action type")]
pub(super) fn update_flight_verb_hints(
    mut hints: ResMut<FlightVerbHints>,
    q_ship: Query<
        (
            Entity,
            Option<&Autopilot>,
            Option<&DominantWell>,
            Option<&TravelLock>,
            Option<&DockedShip>,
            Has<StationMarker>,
        ),
        With<PlayerSpaceshipMarker>,
    >,
    q_connections: Query<&DockingConnection>,
    q_computer: LiveFlightComputers,
    q_capabilities: ShipCapabilityQuery,
    q_thruster: Query<&ChildOf, (With<ThrusterSectionMarker>, Without<SectionInactiveMarker>)>,
    q_rig: Query<(), With<Action<AutopilotStopInput>>>,
    q_modifier: Query<&TriggerState, With<Action<RcsModifierInput>>>,
    q_budget: Query<&RcsBudget>,
    q_motion: Query<(), With<LinearVelocity>>,
    q_names: Query<&Name>,
    ports: DockingPorts,
    admission: DockAdmission,
    sections: SectionHintQuery,
    (bindings, features): (Option<Res<InputBindings>>, Option<Res<InterfaceFeatures>>),
    // One pair: a system takes sixteen parameters at most.
    (device, camera_mode): (
        Res<InputDeviceType>,
        Option<Res<SpaceshipCameraControlMode>>,
    ),
) {
    // The rig is the gate, not the source: a row is drawn only while the rig
    // that answers it exists, so every chip vanishes together on a ship with
    // no flight computer.
    let rig_exists = !q_rig.is_empty();
    // The keycaps an action draws, off the LIVE table. Reading the rig's own
    // `Bindings` matched KEYBOARD entries only, so a verb moved onto a mouse
    // button still fired and lost its chip with no way back except rebinding
    // to a key.
    let keys = |action: &str| -> Vec<String> {
        bindings
            .as_deref()
            .filter(|_| rig_exists)
            .map(|table| taught_keys(table, action, *device))
            .unwrap_or_default()
    };
    let label = |action: &str| -> String { keys(action).pop().unwrap_or_default() };
    // DOCK and HELM hold no pad button of their own: on a pad each is the RCS
    // modifier plus the button of the verb it rides (`on_autopilot_goto_input`,
    // `on_autopilot_orbit_input`).
    let chord = |action: &str| -> (String, Option<String>) {
        let mut keys = keys(action);
        let key = keys.pop().unwrap_or_default();
        (key, keys.pop())
    };
    let (dock_key, dock_modifier) = chord("dock");
    let (helm_key, helm_modifier) = chord("dock_helm");

    // Exactly one player ship, same rule as the Single-based observers.
    let (ship, autopilot, dominant, travel, docked, hub) = match q_ship.single() {
        Ok((entity, autopilot, dominant, travel, docked, hub)) => {
            (Some(entity), autopilot, dominant, travel, docked, hub)
        }
        Err(_) => (None, None, None, None, None, false),
    };
    let connection = docked.and_then(|docked| q_connections.get(docked.connection).ok());
    let helm_held = ship.is_some_and(|ship| {
        connection.is_some_and(|connection| connection.helm == DockedHelmType::Held(ship))
    });
    let helm_fault = connection.is_some_and(|connection| connection.measurement_fault);
    let helm_station =
        connection.is_some_and(|connection| matches!(connection.helm, DockedHelmType::Station(_)));
    // Read off `drives`, the flag every flight writer gates on, not off the
    // helm: the helm changes at once, `drives` at the next fixed tick, and a
    // held pair that cannot be measured never drives at all.
    let docked_without_helm = docked.is_some_and(|docked| !docked.drives);
    let travel = travel.and_then(|travel| travel.0);
    // The partner flies with the pair, so GOTO has nothing to close on it.
    let partner_lock =
        travel.is_some_and(|target| connection.is_some_and(|connection| connection.joins(target)));
    // The autopilot needs a live flight computer and at least one live
    // engine or it disengages on its next tick, so a hint below that bar is
    // dark. The burn needs only the engine.
    let thrusters =
        ship.is_some_and(|ship| q_thruster.iter().any(|&ChildOf(parent)| parent == ship));
    let computer = ship.is_some_and(|ship| ship_has_attitude_authority(ship, &q_computer));
    let hardware = thrusters && computer;
    // A station's STOP brakes on its RCS alone, so its hardware is the
    // computer (`autopilot_step`). Past the RCS gravity authority the STOP
    // ends on its first tick; the hint stays lit, as a drive ship's does
    // in any well.
    let stop_hardware = hardware || (hub && computer);
    // The individual maneuvers are the SHIP's own capabilities, read from the
    // same root the input observers read, so a lit hint and a firing key can
    // never disagree. Kept SEPARATE from `hardware` above (which only asks "is
    // there a live controller + engine"): the two answer different questions -
    // hardware versus permission - and folding them would let a hulk's dead
    // attitude loop silently erase what the ship was configured to do. The
    // `SetShipCapability*` actions flip these.
    let capabilities = ship
        .map(|ship| ship_capabilities(ship, &q_capabilities))
        .unwrap_or_default();
    let engaged = autopilot.is_some();
    let matching = matches!(
        autopilot.map(|ap| ap.action),
        Some(AutopilotAction::MatchTarget { .. })
    );
    let rcs_held = crate::camera::action_held(&q_modifier);
    let drive_held = crate::camera::action_held(&sections.burn);
    let roll_held = crate::camera::action_held(&sections.roll_left)
        || crate::camera::action_held(&sections.roll_right);
    let stopping = matches!(autopilot.map(|ap| ap.action), Some(AutopilotAction::Stop));
    // `on_autopilot_stop_input`'s chord: with no travel lock it is plain X.
    let match_chord = rcs_held && travel.is_some();
    let (stop_verb, stop_flying) = if match_chord {
        (StopVerbType::Match, matching)
    } else {
        (StopVerbType::Stop, stopping)
    };
    // A ship with no RCS budget counts as empty: the quads have nothing to
    // push with, so the RCS chip and the MATCH chord both go dim.
    let magazine_filled = ship
        .and_then(|ship| q_budget.get(ship).ok())
        .is_some_and(|budget| !budget.is_empty());
    // The MATCH branch of `on_autopilot_stop_input`, in its order, so a lit
    // chip and a firing chord cannot disagree. It does not ask for `hardware`.
    let match_available = !docked_without_helm
        && (matching
            || (capabilities.stop_enabled
                && travel.is_some_and(|target| q_motion.contains(target))
                && !partner_lock
                && capabilities.rcs_enabled
                && magazine_filled));
    let orbiting = matches!(
        autopilot.map(|ap| ap.action),
        Some(AutopilotAction::Orbit { .. })
    );
    // A docked hull that does not drive its pair flies nothing: the input
    // observers refuse its drive, trim and maneuvers until it drives again.
    let helm_gate = |ready: bool| VerbHint {
        available: ready && !docked_without_helm,
        ..default()
    };
    // The station's answer, read off the same admission the chip and the
    // request read, so the line and the dark chip can never disagree.
    let dock_refusal = match (ship, travel) {
        (Some(ship), Some(target)) if docked.is_none() => {
            admission.refusal(ship, target).and_then(|refusal| {
                let name = q_names.get(target).map_or("", |name| name.as_str());
                dock_refusal_line(name, refusal)
            })
        }
        _ => None,
    };
    // The weapon chips key off the sections' own bindings, so a section
    // rebound in the Hull pane redraws its chip the way a rig rebind does.
    let section_label = |key: Option<String>| {
        if rig_exists {
            key.unwrap_or_default()
        } else {
            String::new()
        }
    };
    let (turret, turret_key) = section_hint(sections.turrets.iter(), ship, *device);
    let (torpedo_bay, torpedo_key) = section_hint(sections.torpedoes.iter(), ship, *device);
    let (railgun, railgun_key) = section_hint(sections.railguns.iter(), ship, *device);
    let (_, mine_key) = section_hint(sections.miners.iter(), ship, *device);
    let weapons_hot = ship
        .and_then(|ship| sections.hot.get(ship).ok())
        .is_some_and(|hot| hot.0);
    // A lock on a hull with a port is a DOCK worth showing before the gates
    // pass: the chip is dim through the approach and lights when they do.
    let lock_has_port = travel.is_some_and(|target| {
        sections
            .docking
            .iter()
            .any(|&ChildOf(parent)| parent == target)
    });
    // A weapon chip is on the row while the weapons are hot and its section
    // holds a key; the press then fires, so shown and available agree.
    let weapon = |key: String| {
        let shown = weapons_hot && !key.is_empty();
        VerbHint {
            key,
            shown,
            available: shown,
            ..default()
        }
    };

    // TAB opens nothing in a run that shows no interface feature.
    let interface = rig_exists && features.is_some_and(|features| !features.is_empty());
    let next = FlightVerbHints {
        interface: VerbHint {
            key: label("interface_toggle"),
            shown: interface,
            available: interface,
            ..default()
        },
        look: VerbHint {
            key: label("camera_rotate"),
            available: rig_exists,
            ..default()
        },
        free_look: VerbHint {
            key: label("free_look"),
            available: rig_exists,
            ..default()
        },
        free_look_held: matches!(
            camera_mode.as_deref(),
            Some(SpaceshipCameraControlMode::FreeLook)
        ),
        drive: VerbHint {
            key: label("main_drive"),
            shown: rig_exists,
            ..helm_gate(thrusters)
        },
        drive_held,
        // The roll writer (`apply_roll_input`) writes zero while RCS is held
        // or an autopilot owns the command, so the chip is dim then.
        roll: VerbHint {
            key: label("roll_left"),
            pair: rig_exists.then(|| label("roll_right")),
            shown: rig_exists,
            ..helm_gate(hardware && !engaged && !rcs_held)
        },
        roll_held,
        stop: VerbHint {
            key: label("autopilot_stop"),
            shown: rig_exists,
            // The gate of what this press would do. The chord needs the
            // modifier down and a travel lock; else the key is plain STOP,
            // also over a flying match, which it replaces with a STOP burn.
            available: if match_chord {
                match_available
            } else {
                helm_gate(stop_hardware && capabilities.stop_enabled).available
            },
            ..default()
        },
        stop_verb,
        stop_flying,
        rcs_held,
        goto: VerbHint {
            key: label("autopilot_goto"),
            // The partner flies with the pair: no lock to fly to, no chip.
            shown: travel.is_some() && !partner_lock,
            anchor: travel,
            // With the modifier down the press is the DOCK chord, never GOTO.
            ..helm_gate(
                !rcs_held
                    && hardware
                    && capabilities.goto_enabled
                    && travel.is_some()
                    && !partner_lock,
            )
        },
        orbit: VerbHint {
            key: label("autopilot_orbit"),
            shown: dominant.is_some() || orbiting,
            anchor: dominant.map(|well| **well),
            // With the modifier down the press is the HELM chord, never ORBIT.
            ..helm_gate(
                !rcs_held
                    && hardware
                    && capabilities.orbit_enabled
                    && dominant.is_some()
                    && !orbiting,
            )
        },
        cancel: VerbHint {
            key: label("autopilot_off"),
            // Z always answers while engaged, even on a crippled ship.
            shown: engaged,
            available: engaged,
            ..default()
        },
        radar: VerbHint {
            key: label("radar_hold"),
            shown: rig_exists,
            available: capabilities.lock_enabled,
            ..default()
        },
        // The one verb whose availability is the real answer: the search that
        // lights the chip is the search the command runs, so a lit DOCK means
        // a pair exists on these two hulls at this instant. While the hull IS
        // docked the same key undocks, so the chip stays lit - and the HUD
        // draws it inverted, because that is the state the key would leave.
        dock: VerbHint {
            key: dock_key,
            modifier: dock_modifier,
            pair: None,
            // A hub is never docked and never docks: DOCK does nothing on
            // it, so it shows no chip.
            shown: (docked.is_some() || lock_has_port) && !hub,
            available: !hub
                && (docked.is_some()
                    || ship.is_some_and(|ship| {
                        capabilities.dock_enabled
                            && travel.is_some_and(|target| {
                                admission.admits(ship, target)
                                    && ports.best_candidate(ship, target).is_some()
                            })
                    })),
            anchor: travel,
        },
        rcs: VerbHint {
            // Lit only while the computer grants RCS, the magazine has
            // something in it, and only to the pair's driver while docked.
            key: label("rcs_modifier"),
            shown: rig_exists,
            ..helm_gate(capabilities.rcs_enabled && magazine_filled)
        },
        helm: VerbHint {
            key: helm_key,
            modifier: helm_modifier,
            pair: None,
            shown: docked.is_some(),
            // A fault refuses taking the helm, never handing it back; a
            // living station refuses both.
            available: docked.is_some() && !helm_station && (helm_held || !helm_fault),
            anchor: None,
        },
        helm_held,
        helm_fault,
        helm_station,
        dock_refusal,
        mine: {
            let key = section_label(mine_key);
            let shown = !key.is_empty();
            VerbHint {
                key,
                shown,
                available: shown,
                ..default()
            }
        },
        aim: VerbHint {
            key: label("combat_stance"),
            shown: turret || torpedo_bay || railgun,
            // The stance is also a view, so a hull with no weapon can take it.
            // Only a lesson's own key row shows the chip on such a hull.
            available: true,
            ..default()
        },
        fire: weapon(section_label(turret_key)),
        torpedo: weapon(section_label(torpedo_key)),
        railgun: weapon(section_label(railgun_key)),
        engaged,
    };
    // set_if_neq semantics by hand: only dirty the resource on real change.
    if *hints != next {
        *hints = next;
    }
}
