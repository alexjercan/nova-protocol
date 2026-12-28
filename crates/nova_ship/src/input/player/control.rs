//! Scenario-owned suspension of the human helm and its held intent.

use bevy::prelude::*;
use nova_gameplay::{
    prelude::*,
    transform::prelude::{PointRollInput, PointRotationInput, PointRotationOutput},
};

use crate::prelude::*;

/// Whether a cinematic or another explicit scenario beat owns player control.
///
/// This blocks only human gameplay input. Simulation, autopilot, AI, scripted
/// orders, timers, and weapons already in flight continue normally.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub struct PlayerControlSuspended(pub bool);

impl PlayerControlSuspended {
    /// Whether human gameplay input is currently blocked.
    pub fn is_suspended(&self) -> bool {
        self.0
    }
}

/// Whether player gameplay input must be ignored.
///
/// The optional resource keeps focused input test rigs valid when they do not
/// install the full player-input plugin.
pub(crate) fn player_control_is_suspended(control: Option<Res<PlayerControlSuspended>>) -> bool {
    control.is_some_and(|control| control.is_suspended())
}

/// Write one manual RCS command (`command` maps the held intent to the new
/// one) onto the player's hull.
///
/// A maneuver still engaged under SHIFT - the MATCH chord - ends first, as any
/// manual flight input ends one, and the command still flies this frame: it is
/// queued after the removal, whose `on_autopilot_removed_cool_engines` observer
/// zeroes the intent the autopilot left, so it starts from zero.
pub(crate) fn command_manual_rcs(
    commands: &mut Commands,
    ship: Entity,
    intent: &mut RcsIntent,
    engaged: bool,
    command: impl FnOnce(Vec3) -> Vec3,
) {
    if engaged {
        debug!("command_manual_rcs: manual RCS input disengages the autopilot");
        commands
            .entity(ship)
            .remove::<Autopilot>()
            .insert(RcsIntent(command(Vec3::ZERO)));
    } else {
        intent.0 = command(intent.0);
    }
}

/// Suspend player gameplay input and clear every held ship-control intent.
///
/// Idempotent so repeated authored suspension cannot accumulate ownership or
/// require matching resume counts.
pub fn suspend_player_control(world: &mut World) {
    world.insert_resource(PlayerControlSuspended(true));
    clear_player_control_intent(world);
}

/// Restore player gameplay input. Idempotent for reliable teardown and repeat
/// action handling.
pub fn resume_player_control(world: &mut World) {
    world.insert_resource(PlayerControlSuspended(false));
}

/// Let go of every held ship control, as the player's hands leave the helm for
/// the TAB interface. An engaged autopilot, the locks and point defence go on.
pub(crate) fn let_go_of_the_controls(world: &mut World) {
    clear_player_control_intent(world);
}

fn clear_player_control_intent(world: &mut World) {
    let players: Vec<(Entity, Quat)> = world
        .query_filtered::<(Entity, &Transform), With<PlayerSpaceshipMarker>>()
        .iter(world)
        .map(|(entity, transform)| (entity, transform.rotation))
        .collect();

    for &(player, rotation) in &players {
        if let Some(mut intent) = world.get_mut::<FlightIntent>(player) {
            intent.burn = 0.0;
        }
        if let Some(mut intent) = world.get_mut::<RcsIntent>(player) {
            intent.0 = Vec3::ZERO;
        }
        if let Some(mut raised) = world.get_mut::<WeaponsRaised>(player) {
            raised.0 = false;
        }
        world
            .entity_mut(player)
            .remove::<RcsActive>()
            .remove::<RadarState>();

        let controllers: Vec<Entity> = world
            .query::<(Entity, &ChildOf, &ControllerSectionRotationInput)>()
            .iter(world)
            .filter_map(|(entity, &ChildOf(parent), _)| (parent == player).then_some(entity))
            .collect();
        for controller in controllers {
            **world
                .get_mut::<ControllerSectionRotationInput>(controller)
                .expect("the collected controller still exists") = rotation;
        }

        clear_section_inputs(world, player);
    }

    if let Some(mut mode) = world.get_resource_mut::<SpaceshipCameraControlMode>() {
        *mode = SpaceshipCameraControlMode::Normal;
    }
    for mut input in world.query::<&mut PointRotationInput>().iter_mut(world) {
        **input = Vec2::ZERO;
    }
    for mut roll in world.query::<&mut PointRollInput>().iter_mut(world) {
        **roll = 0.0;
    }
    let player_rotation = players
        .first()
        .map_or(Quat::IDENTITY, |(_, rotation)| *rotation);
    for mut output in world.query::<&mut PointRotationOutput>().iter_mut(world) {
        **output = player_rotation;
    }
}

/// Take the player's control off `root`, the root a Switch leaves: its held
/// intent and section inputs zero, and it loses the marker, the flight
/// intent and drive latch, the targeting state, an engaged maneuver, every
/// section's key binding and every turret's point-defense mount. What the
/// root runs next (an AI, a berth) is its own terms' to install.
///
/// The marker goes with the rest in one removal, so its observers take down
/// the flight rig and the HUD before the next root takes the marker: two
/// roots never hold it at once.
pub fn release_player_control(world: &mut World, root: Entity) {
    if let Some(mut intent) = world.get_mut::<RcsIntent>(root) {
        intent.0 = Vec3::ZERO;
    }
    clear_section_inputs(world, root);
    // A stale `FlightIntent` would drive the root's unbound thrusters
    // (`manual_burn_system` keys on it, not on the marker), and the
    // targeting state carries the player's sensor reach.
    world.entity_mut(root).remove::<(
        PlayerSpaceshipMarker,
        FlightIntent,
        MainDriveCommanded,
        RcsActive,
        RadarState,
        Autopilot,
        TravelLock,
        CombatLock,
        LockFocus,
        ComponentLock,
        ThreatContacts,
        WeaponsHot,
        SensorRange,
        SensorContacts,
    )>();
    // The player's camera, guns and magazine readouts: a hull the AI flies
    // writes its own stance, and an idle hull none.
    world
        .entity_mut(root)
        .remove::<(WeaponsRaised, BurnPush, AmmoReserveWarnings)>();
    let sections: Vec<Entity> = world
        .get::<Children>(root)
        .into_iter()
        .flatten()
        .copied()
        .collect();
    for section in sections {
        world.entity_mut(section).remove::<(
            SpaceshipThrusterInputBinding,
            SpaceshipTurretInputBinding,
            SpaceshipTorpedoInputBinding,
            SpaceshipRailgunInputBinding,
            SpaceshipMiningInputBinding,
            PointDefenseMount,
        )>();
        // The player's aim leaves with the player.
        if let Some(mut target) = world.get_mut::<TurretSectionTargetInput>(section) {
            target.0 = None;
        }
        if let Some(mut aim) = world.get_mut::<TurretSectionAimPoint>(section) {
            aim.0 = None;
        }
    }
}

fn clear_section_inputs(world: &mut World, player: Entity) {
    for mut input in world
        .query::<(&ChildOf, &mut ThrusterSectionInput)>()
        .iter_mut(world)
        .filter_map(|(&ChildOf(parent), input)| (parent == player).then_some(input))
    {
        **input = 0.0;
    }
    for mut input in world
        .query::<(&ChildOf, &mut TurretSectionInput)>()
        .iter_mut(world)
        .filter_map(|(&ChildOf(parent), input)| (parent == player).then_some(input))
    {
        **input = false;
    }
    for mut input in world
        .query::<(&ChildOf, &mut TorpedoSectionInput)>()
        .iter_mut(world)
        .filter_map(|(&ChildOf(parent), input)| (parent == player).then_some(input))
    {
        **input = false;
    }
    for mut input in world
        .query::<(&ChildOf, &mut RailgunSectionInput)>()
        .iter_mut(world)
        .filter_map(|(&ChildOf(parent), input)| (parent == player).then_some(input))
    {
        **input = false;
    }
    for mut held in world
        .query::<(&ChildOf, &mut MiningSectionHeld)>()
        .iter_mut(world)
        .filter_map(|(&ChildOf(parent), held)| (parent == player).then_some(held))
    {
        **held = false;
    }
}

#[cfg(test)]
mod tests {
    use nova_gameplay::transform::prelude::{PointRotationInput, PointRotationOutput};

    use super::*;

    #[test]
    fn suspension_clears_every_held_player_intent_and_repeat_actions_are_safe() {
        let mut world = World::new();
        world.insert_resource(SpaceshipCameraControlMode::Turret);
        let rotation = Quat::from_rotation_y(0.7);
        let player = world
            .spawn((
                PlayerSpaceshipMarker,
                Transform::from_rotation(rotation),
                FlightIntent { burn: 1.0 },
                RcsIntent(Vec3::ONE),
                RcsActive,
                RadarState::default(),
                WeaponsRaised(true),
            ))
            .id();
        let controller = world
            .spawn((
                ChildOf(player),
                ControllerSectionRotationInput(Quat::IDENTITY),
            ))
            .id();
        let thruster = world
            .spawn((ChildOf(player), ThrusterSectionInput(1.0)))
            .id();
        let turret = world
            .spawn((ChildOf(player), TurretSectionInput(true)))
            .id();
        let torpedo = world
            .spawn((ChildOf(player), TorpedoSectionInput(true)))
            .id();
        let railgun = world
            .spawn((ChildOf(player), RailgunSectionInput(true)))
            .id();
        let look = world
            .spawn((
                PointRotationInput(Vec2::ONE),
                PointRotationOutput(Quat::from_rotation_x(0.4)),
            ))
            .id();

        suspend_player_control(&mut world);
        suspend_player_control(&mut world);

        assert!(world.resource::<PlayerControlSuspended>().is_suspended());
        assert_eq!(world.get::<FlightIntent>(player).unwrap().burn, 0.0);
        assert_eq!(world.get::<RcsIntent>(player).unwrap().0, Vec3::ZERO);
        assert!(world.get::<RcsActive>(player).is_none());
        assert!(world.get::<RadarState>(player).is_none());
        assert_eq!(
            world.get::<WeaponsRaised>(player),
            Some(&WeaponsRaised(false))
        );
        assert_eq!(
            **world
                .get::<ControllerSectionRotationInput>(controller)
                .unwrap(),
            rotation
        );
        assert_eq!(**world.get::<ThrusterSectionInput>(thruster).unwrap(), 0.0);
        assert!(!**world.get::<TurretSectionInput>(turret).unwrap());
        assert!(!**world.get::<TorpedoSectionInput>(torpedo).unwrap());
        assert!(!**world.get::<RailgunSectionInput>(railgun).unwrap());
        assert_eq!(**world.get::<PointRotationInput>(look).unwrap(), Vec2::ZERO);
        assert_eq!(**world.get::<PointRotationOutput>(look).unwrap(), rotation);
        assert_eq!(
            *world.resource::<SpaceshipCameraControlMode>(),
            SpaceshipCameraControlMode::Normal
        );

        resume_player_control(&mut world);
        resume_player_control(&mut world);
        assert!(!world.resource::<PlayerControlSuspended>().is_suspended());
    }
}
