//! Who holds each of the player's mounts: the ownership precedence, the aim
//! and trigger the Flight Computer drives a mount it holds with, and the thin
//! line that says so on screen.
//!
//! # The precedence, per mount
//!
//! 1. [`MountAuthority::PlayerLock`] - a combat lock (the CTRL targeting flow)
//!    is on a target, and every mount follows it.
//! 2. [`MountAuthority::PlayerManual`] - the weapons are RAISED (RMB) and the
//!    mounts follow the crosshair. THE SEAM: a future RMB combat mode is a
//!    refinement of this tier, not a fourth one.
//! 3. [`MountAuthority::FlightComputer`] - nobody is using the battery, so the
//!    computer works the idle mounts against inbound ordnance.
//! 4. [`MountAuthority::Cold`] - the computer is not allowed to (the verb is
//!    withheld) or not allowed YET (the release grace is still running).
//!
//! It is resolved per MOUNT. The lock and the raise are ship-wide signals, but
//! they take only the mounts the player has a key for: a turret with no key
//! cannot be fired by hand, so the computer keeps it in every stance.
//!
//! # Why the computer may fire a COLD ship
//!
//! The weapons safety is the player's trigger discipline: SAFE unless raised or
//! locked. An idle battery is exactly the state this feature exists for, so a
//! mount the computer holds is exempt from it in the section fire path. The
//! exemption is narrow by construction - it needs both an assignment and the
//! computer tier, and the assignment can only ever be an inbound HOSTILE
//! torpedo.

use std::collections::BTreeMap;

use avian3d::prelude::*;
use bevy::prelude::*;
use nova_gameplay::prelude::*;

use super::{assignment::TurretDefenseTarget, mount_may_shoot};
use crate::{
    flight::{ship_capabilities, ShipCapabilityQuery},
    prelude::*,
};

/// How long a mount stays the player's after the player stops using it, before
/// the computer may take it back.
///
/// The owner called it "like a debounce", and that is exactly what it is for.
/// The player's own gestures have GAPS in them: a tap-clear is a sub-
/// [`RADAR_TAP_SECS`] press on the way to the next lock, and RMB comes up
/// between bursts. Without a grace the battery would swing away from the
/// crosshair and back inside one gesture, which is the swinging-and-hitting-
/// nothing that the assignment's own dwell exists to prevent - and it would do
/// it while the player was mid-aim, so it would read as the ship fighting the
/// helm.
///
/// Two tap windows. Long enough to cover a release-and-re-press; short against
/// the thing being defended against, which crosses ~3% of the 150 u point-
/// defence envelope in that time at torpedo speeds.
pub const POINT_DEFENSE_REGRASP_SECS: f32 = 2.0 * RADAR_TAP_SECS;

/// Which authority holds one mount this frame, highest first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum MountAuthority {
    /// A combat lock holds it: the CTRL targeting flow chose the target and
    /// every mount follows it, raised or not (the LOCK-WINS routing).
    PlayerLock,
    /// Manual gunnery holds it: the weapons are raised and the mount follows
    /// the crosshair.
    ///
    /// THE SEAM. A future RMB combat mode - per-mount manual control, a
    /// gunnery sub-mode, anything the player drives a single mount with -
    /// plugs in HERE, as a refinement of this tier inside [`mount_authority`].
    /// It does not need a new tier, because "the player is working this mount
    /// by hand" is already what this one means.
    PlayerManual,
    /// The Flight Computer holds it: the battery is idle and the computer's
    /// point defence may assign and fire it.
    FlightComputer,
    /// Nobody holds it. The default, because a mount that has never been
    /// resolved must not read as claimed.
    #[default]
    Cold,
}

impl MountAuthority {
    /// Whether the PLAYER holds the mount (either of the two top tiers).
    pub fn is_player(self) -> bool {
        matches!(self, Self::PlayerLock | Self::PlayerManual)
    }
}

/// Per-mount point-defence ownership on the PLAYER's hull. A turret without one
/// belongs to whoever flies its ship outright (an AI hull's whole battery).
///
/// The section freeze keeps it, so a save taken inside the release grace
/// loads with the grace left, not with the computer free to take the mount.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
#[reflect(Component)]
pub struct PointDefenseMount {
    /// Who held the mount at the last resolve.
    pub authority: MountAuthority,
    /// Seconds left of [`POINT_DEFENSE_REGRASP_SECS`] before the computer may
    /// take the mount back. Reset to the full grace every frame the player
    /// holds it, so the clock starts at the RELEASE.
    pub regrasp: f32,
    /// Whether the COMPUTER is the one holding this mount's trigger down.
    ///
    /// The fire inputs are latched bools, so without this the computer's held
    /// trigger would survive into the player's hands the instant the player
    /// raised - a mount firing that nobody pressed. It is the same
    /// fresh-press discipline the weapons-safety trigger-interrupt enforces.
    pub firing: bool,
}

impl PointDefenseMount {
    /// Whether the computer is allowed to work this mount.
    pub fn computer_owns(&self) -> bool {
        self.authority == MountAuthority::FlightComputer
    }
}

/// Whether the computer is ACTUALLY working this mount: it owns it and has
/// something for it to shoot.
///
/// The pair, not the tier alone. An owned mount with nothing inbound is left to
/// the player's own aim feed, so an idle battery keeps tracking the crosshair
/// exactly as it always has, and the change is invisible until a torpedo turns
/// up.
pub fn flight_computer_works(
    mount: Option<&PointDefenseMount>,
    assignment: Option<&TurretDefenseTarget>,
) -> bool {
    mount.is_some_and(PointDefenseMount::computer_owns) && assignment.is_some_and(|a| a.is_some())
}

/// The precedence itself, as one pure function - the whole rule in one place,
/// and the one place a future combat mode edits.
fn mount_authority(locked: bool, raised: bool, granted: bool, regrasp: f32) -> MountAuthority {
    if locked {
        MountAuthority::PlayerLock
    } else if raised {
        MountAuthority::PlayerManual
    } else if granted && regrasp <= 0.0 {
        MountAuthority::FlightComputer
    } else {
        MountAuthority::Cold
    }
}

/// Give every turret on the player's hull its ownership slot.
///
/// Same reasoning as the defense slot beside it: a turret's ship is only
/// knowable once it is parented, so this is a system rather than a `#[require]`.
pub(super) fn insert_point_defense_mount(
    mut commands: Commands,
    q_turret: Query<(Entity, &ChildOf), (With<TurretSectionMarker>, Without<PointDefenseMount>)>,
    q_ship: Query<(), (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>,
) {
    for (turret, ChildOf(ship)) in &q_turret {
        if q_ship.contains(*ship) {
            commands.entity(turret).insert(PointDefenseMount::default());
        }
    }
}

/// Resolve the precedence on every one of the player's mounts, and run the
/// release grace.
///
/// Runs BEFORE the assignment pass: a mount the player just took must be out of
/// the computer's pool the same frame, or the claim it still holds keeps a
/// torpedo away from a mount that could work it.
#[expect(
    clippy::type_complexity,
    reason = "one query term per precedence input"
)]
pub(super) fn update_point_defense_ownership(
    time: Res<Time>,
    q_ship: Query<
        (Entity, &CombatLock, Option<&WeaponsRaised>),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
    q_capabilities: ShipCapabilityQuery,
    mut q_turret: Query<
        (
            Entity,
            &ChildOf,
            &mut PointDefenseMount,
            Option<&SpaceshipTurretInputBinding>,
        ),
        With<TurretSectionMarker>,
    >,
) {
    let delta = time.delta_secs();
    let mut changes: BTreeMap<Entity, [usize; 4]> = BTreeMap::new();
    for (turret, ChildOf(ship), mut mount, binding) in &mut q_turret {
        let Ok((ship, lock, raised)) = q_ship.get(*ship) else {
            continue;
        };
        let has_key = binding.is_some_and(|keys| !keys.is_empty());
        let locked = has_key && lock.0.is_some();
        let raised = has_key && raised.is_some_and(|raised| raised.0);

        // The grace clock: held by the player = full, otherwise counting down.
        // Reading it from the PLAYER's two tiers rather than from the resolved
        // authority is what makes it a release timer - a mount sitting in
        // `Cold` because the capability is off is not serving a grace it would
        // have to serve again later.
        let next = if locked || raised {
            mount.regrasp = POINT_DEFENSE_REGRASP_SECS;
            mount_authority(locked, raised, false, mount.regrasp)
        } else {
            mount.regrasp = (mount.regrasp - delta).max(0.0);
            // A ship that authored nothing keeps its guns: the capability
            // default is enabled, which is what the bare rigs the examples and
            // the section ranges fly depend on.
            let granted = ship_capabilities(ship, &q_capabilities).point_defense_enabled;
            mount_authority(false, false, granted, mount.regrasp)
        };

        if mount.authority != next {
            trace!("update_point_defense_ownership: mount {turret:?} -> {next:?}");
            let count = &mut changes.entry(ship).or_default()[match next {
                MountAuthority::Cold => 0,
                MountAuthority::FlightComputer => 1,
                MountAuthority::PlayerManual => 2,
                MountAuthority::PlayerLock => 3,
            }];
            *count += 1;
        }
        mount.authority = next;
    }

    for (ship, [cold, computer, manual, locked]) in changes {
        debug!(
            "update_point_defense_ownership: ship {ship:?}: mount transitions to Cold {cold}, \
             FlightComputer {computer}, PlayerManual {manual}, PlayerLock {locked}"
        );
    }
}

/// Aim every mount the computer is working at the torpedo it was assigned.
///
/// The player's own turret feed skips these mounts, so this is the only writer
/// while the computer holds one; both write the same pair of section inputs, so
/// the lead solve, the hinge pass and the fire gate downstream cannot tell the
/// difference between a computer-aimed mount and a player-aimed one.
pub(super) fn update_point_defense_aim(
    mut q_turret: Query<(
        &PointDefenseMount,
        &TurretDefenseTarget,
        &mut TurretSectionTargetInput,
        &mut TurretSectionTargetVelocity,
        &mut TurretSectionTargetEntity,
        &mut TurretSectionTargetRadius,
    )>,
    q_torpedo: Query<(
        &Transform,
        Option<&LinearVelocity>,
        Option<&TargetHitRadius>,
    )>,
) {
    for (mount, assignment, mut target, mut velocity, mut tracked, mut radius) in &mut q_turret {
        if !flight_computer_works(Some(mount), Some(assignment)) {
            continue;
        }
        // `flight_computer_works` proved the assignment is Some; a torpedo that
        // died between the assignment pass and here simply leaves the mount on
        // its last aim for one frame, and the next pass clears the claim.
        let Some(torpedo) = **assignment else {
            continue;
        };
        let Ok((transform, torpedo_velocity, hit_radius)) = q_torpedo.get(torpedo) else {
            continue;
        };
        **target = Some(transform.translation);
        **velocity = torpedo_velocity.map(|v| **v).unwrap_or(Vec3::ZERO);
        // Names the body the velocity belongs to, so the mount's track starts
        // over when the assignment moves to a different torpedo.
        **tracked = Some(torpedo);
        // A torpedo is metres across, so the fire gate is a cone that fits one
        // rather than the fixed precision angle a bare point gets.
        **radius = hit_radius.map(|radius| **radius);
    }
}

/// Hold the trigger of every mount the computer is working, once its barrel
/// bears.
///
/// No magazine-share gate and no line-of-fire ray, matching the AI's own
/// point-defense arm: inbound ordnance is the one case where a wasted round
/// beats a held trigger. It applies [`mount_may_shoot`](super::mount_may_shoot):
/// the same range gate and bearing cone the AI trigger uses, taken off
/// the torpedo's own size, not a second looser number.
pub(super) fn update_point_defense_trigger(
    mut q_turret: Query<(
        &mut PointDefenseMount,
        &TurretDefenseTarget,
        &TurretSectionMuzzleEntity,
        &TurretSectionAimPoint,
        &TurretEngineFigures,
        &mut TurretSectionInput,
    )>,
    q_muzzle: Query<&GlobalTransform, With<TurretSectionBarrelMuzzleMarker>>,
    q_torpedo: Query<(
        &Transform,
        Option<&ComputedCenterOfMass>,
        Option<&TargetHitRadius>,
    )>,
) {
    for (mut mount, assignment, muzzle, aim_point, figures, mut input) in &mut q_turret {
        // Not ours: release only what WE are holding down. Stomping the input
        // unconditionally would fight the player's own trigger every frame.
        if !flight_computer_works(Some(&mount), Some(assignment)) {
            if mount.firing {
                **input = false;
                mount.firing = false;
            }
            continue;
        }

        let target = (**assignment)
            .and_then(|torpedo| q_torpedo.get(torpedo).ok())
            .map(|(transform, com, hit_radius)| {
                (
                    live_structure_anchor(transform, com),
                    hit_radius.map(|radius| **radius),
                )
            });
        let muzzle_transform = q_muzzle.get(**muzzle).ok();
        let shoot = match (target, muzzle_transform) {
            // Align against the LEADED aim point the turret actually steers to,
            // falling back to the raw anchor before the lead resolves - a mount
            // correctly leading a crosser never bears on the anchor itself.
            (Some((anchor, hit_radius)), Some(muzzle_transform)) => mount_may_shoot(
                muzzle_transform,
                figures,
                anchor,
                aim_point.unwrap_or(anchor),
                hit_radius,
            ),
            _ => false,
        };

        if **input != shoot {
            **input = shoot;
        }
        mount.firing = shoot;
    }
}

/// The gizmo group the point-defence lines draw in: their own, so the width
/// below is theirs alone and does not thin the juice flashes.
#[derive(Clone, Default, Reflect, GizmoConfigGroup)]
pub struct PointDefenseGizmos;

/// Line width (px) of a point-defence line. Deliberately under the 2.0 px gizmo
/// default: this is an ambient readout of what the ship is doing on its own,
/// not a HUD element, and it is drawn once per engaged mount - a full battery
/// answering a salvo must still read as a fight rather than as a diagram.
const POINT_DEFENSE_LINE_WIDTH: f32 = 0.75;

/// Colour of a point-defence line: warm gunnery amber, at the alpha that keeps
/// it ambient.
const POINT_DEFENSE_LINE_COLOR: Color = Color::srgba(1.0, 0.72, 0.28, 0.35);

/// Draw one thin line from each mount the COMPUTER is working to the torpedo it
/// is working, so an autonomous battery is legible: which mounts the ship took,
/// and what each one picked.
///
/// Only those mounts. A player-held mount is the player's aim and already has a
/// crosshair and an inset; drawing a second line to it would say the ship was
/// doing something it is not.
pub(super) fn draw_point_defense_lines(
    mut gizmos: Gizmos<PointDefenseGizmos>,
    q_turret: Query<(
        &PointDefenseMount,
        &TurretDefenseTarget,
        &TurretSectionMuzzleEntity,
    )>,
    q_muzzle: Query<&GlobalTransform, With<TurretSectionBarrelMuzzleMarker>>,
    q_torpedo: Query<&GlobalTransform, With<TorpedoProjectileMarker>>,
) {
    for (mount, assignment, muzzle) in &q_turret {
        if !flight_computer_works(Some(mount), Some(assignment)) {
            continue;
        }
        let (Some(torpedo), Ok(muzzle)) = (**assignment, q_muzzle.get(**muzzle)) else {
            continue;
        };
        let Ok(target) = q_torpedo.get(torpedo) else {
            continue;
        };
        gizmos.line(
            muzzle.translation(),
            target.translation(),
            POINT_DEFENSE_LINE_COLOR,
        );
    }
}

/// The gizmo group's config: the thin line the owner asked for.
pub(super) fn point_defense_gizmo_config() -> GizmoConfig {
    GizmoConfig {
        line: GizmoLineConfig {
            width: POINT_DEFENSE_LINE_WIDTH,
            ..default()
        },
        ..default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turret_with_no_key_stays_with_the_flight_computer_when_the_player_takes_the_rest() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.add_systems(Update, update_point_defense_ownership);
        let target = app.world_mut().spawn_empty().id();
        let ship = app
            .world_mut()
            .spawn((
                SpaceshipRootMarker,
                PlayerSpaceshipMarker,
                CombatLock(None),
                WeaponsRaised(false),
            ))
            .id();
        let mut turret = || {
            app.world_mut()
                .spawn((
                    TurretSectionMarker,
                    PointDefenseMount::default(),
                    ChildOf(ship),
                ))
                .id()
        };
        let (bound, unbound, cleared) = (turret(), turret(), turret());
        app.world_mut()
            .entity_mut(bound)
            .insert(SpaceshipTurretInputBinding(vec![MouseButton::Left.into()]));
        app.world_mut()
            .entity_mut(cleared)
            .insert(SpaceshipTurretInputBinding(vec![]));

        for (raised, lock, held) in [
            (false, None, MountAuthority::FlightComputer),
            (true, None, MountAuthority::PlayerManual),
            (true, Some(target), MountAuthority::PlayerLock),
        ] {
            app.world_mut()
                .entity_mut(ship)
                .insert((WeaponsRaised(raised), CombatLock(lock)));
            app.update();
            let authority = |turret| {
                app.world()
                    .get::<PointDefenseMount>(turret)
                    .unwrap()
                    .authority
            };
            assert_eq!(authority(bound), held);
            assert_eq!(authority(unbound), MountAuthority::FlightComputer);
            assert_eq!(authority(cleared), MountAuthority::FlightComputer);
        }
    }
}
