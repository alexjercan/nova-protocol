//! The player's target locks: DELIBERATE radar acquisition onto two sticky
//! ship-root lock slots.
//!
//! - [`TravelLock`] (white crosshair): the nav designation GOTO reads.
//! - [`CombatLock`] (red crosshair): what guns/torpedoes/focus/inset read.
//! - Hold CTRL (`RadarHoldInput`, a `Hold` condition) = radar on: the
//!   picker live-retargets to the nearest body under the SCREEN CENTRE
//!   ([`ScreenCentreRay`](crate::camera::prelude::ScreenCentreRay)): the
//!   first pickable hull the camera's centre ray meets, or a body whose
//!   anchor projects within [`RADAR_PICK_TOLERANCE`] of the centre. Both
//!   slots pick this way. At the hold THRESHOLD the destination slot is
//!   latched from the CURRENT raised stance (combat while RMB holds the
//!   weapons raised, else travel) and written LIVE with the candidate every
//!   held frame after its dwell (keep-last: sweeping over empty space never
//!   drops the lock). Releasing RMB under a combat hold turns the search to
//!   travel that frame: the combat candidate and dwell are dropped, the
//!   travel pick earns its own dwell, and the combat lock already held stays.
//!   Releasing CTRL just ends the search - the locks stick, and a later RMB
//!   release acquires nothing. A hold that never resolves a candidate leaves
//!   the slots untouched.
//! - Tap CTRL (`RadarClearInput`, a `Tap` condition) = staged clear: the
//!   combat lock first, then the travel lock (disengaging an engaged GOTO);
//!   while raised, only ever the combat lock.
//! - Only an engaged GOTO locks passively: an empty travel lock takes the
//!   GOTO's target the frame that target is in sight, with no dwell, so a
//!   Map GOTO set beyond sensor range is locked for DOCK on the approach.
//!   The old aim-assist cone auto-pick and the close-range signature
//!   auto-acquire are gone. Locks clear naturally on
//!   death/despawn, out-of-range and a hostile target turning non-hostile.
//!   A lock never times out: hold one through a long approach and it is still
//!   there. Every one of those drops names itself: a `debug!` line plus a
//!   [`CombatLockDropped`] message carrying the [`CombatLockDrop`] branch, so
//!   "why did my lock let go?" is answerable from a run rather than guessed.
//!
//! - A lock is a radio LINK, so it needs LINE OF SIGHT. A body that stops
//!   radar ([`RadarOccluder`] - an asteroid, a planetoid) standing between the
//!   scanner and a candidate takes that candidate out of the picker's set, and
//!   breaks BOTH held slots on the `Occluded` branch. Neither re-locks on its
//!   own when the line clears: a radar sweep held through cover may acquire
//!   again after a fresh dwell, and only an engaged GOTO takes back its own
//!   target. An already engaged GOTO is not a designation and keeps flying -
//!   [`AutopilotAction::Goto`](crate::flight::prelude::AutopilotAction) owns
//!   its target - so losing the lock never ends a trip; the player's tap-clear
//!   does.
//!   A dust or gas cloud ([`RadarOccluder::Cloud`]) stands in the line to a
//!   ship or a torpedo more than 200 m away only: stations, rocks, worlds and beacons stay lockable
//!   through it.
//!
//! [`SensorContacts`] is where "what can this ship see" is decided, ONCE per
//! observing ship per frame, under one range/visibility/relation policy that
//! the player's locks, the radar picker and an AI picket all read. An NPC
//! observer's line is asked only for what its acquisition can pick; every
//! other contact it publishes is [`SightType::Unchecked`], never visible or
//! hidden. The
//! scanner-wave RANGE model (LockSignature) is the target's half of it and
//! [`SensorRange`] the observer's; [`ThreatContacts`] keeps the ranked hostile
//! set alive for the edge-indicator arrows. All state lives on the ship root
//! as components (respawn hygiene).
//!
//! ENGINE UNITS throughout: a lock gate is compared against a Bevy
//! `GlobalTransform` every frame, so every range and signature here is world
//! units, one of which is 10 m. A scenario authors a signature in METERS and
//! the loader crosses the seam once, at spawn.

use bevy::prelude::*;
use nova_gameplay::prelude::*;

mod component_lock;
mod contacts;
mod gesture;
pub(crate) mod occlusion;
pub mod radar;
pub mod safety;
mod sensing;
mod state;

use component_lock::update_component_lock;
use contacts::{tick_lock_focus, update_contacts_and_locks};
use gesture::{on_lock_clear_tap, on_radar_cancel, on_radar_commit, on_radar_start};
use radar::update_radar_search;
use safety::{enforce_safety_trigger_interrupt, update_weapons_safety};
pub(crate) use sensing::update_sensor_contacts;

pub(crate) use self::{
    component_lock::{
        on_component_cycle_next, on_component_cycle_prev, step_component_lock,
        ComponentCycleNextInput, ComponentCyclePrevInput, RCS_SCROLL_STEP,
    },
    gesture::{RadarClearInput, RadarHoldInput},
};
pub use self::{
    component_lock::{ComponentLock, ComponentLockMode},
    contacts::LockFocus,
    gesture::RADAR_TAP_SECS,
    radar::RADAR_PICK_TOLERANCE,
    sensing::{
        SensorContact, SensorContacts, SensorRange, SightType, AI_SENSOR_RANGE, PLAYER_SENSOR_RANGE,
    },
    state::{
        targeting_state, CombatLock, CombatLockDrop, CombatLockDropped, LockClearedToast,
        LockSignature, RadarDenied, RadarLockAcquired, RadarOccluder, RadarRetargeted, RadarSlot,
        RadarState, TargetingSettings, ThreatContacts, TravelLock, WeaponsHot,
    },
};

/// The radar and lock state with its messages and settings, the decay constants, and
/// `SpaceshipTargetingPlugin` with `SpaceshipTargetingSystems`.
pub mod prelude {
    pub use super::{
        targeting_state, CombatLock, CombatLockDrop, CombatLockDropped, ComponentLock,
        ComponentLockMode, LockClearedToast, LockFocus, LockSignature, RadarDenied,
        RadarLockAcquired, RadarOccluder, RadarRetargeted, RadarSlot, RadarState, SensorContact,
        SensorContactSystems, SensorContacts, SensorRange, SightType, SpaceshipTargetingPlugin,
        SpaceshipTargetingSystems, TargetingSettings, ThreatContacts, TravelLock, WeaponsHot,
        AI_SENSOR_RANGE, PLAYER_SENSOR_RANGE, RADAR_PICK_TOLERANCE, RADAR_TAP_SECS,
    };
}

/// System set for the lock update, so consumers (torpedo commit, turret
/// feed) can order after it.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct SpaceshipTargetingSystems;

/// System set for the ONE sensor pass, so both consumers of it - the player's
/// lock upkeep here and the AI's acquisition in
/// [`SpaceshipAIInputPlugin`](crate::input::ai::SpaceshipAIInputPlugin) - can
/// state that they read what it published rather than racing it.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct SensorContactSystems;

/// Plugin owning the lock components, the radar gesture and the per-frame
/// contact/validity upkeep.
pub struct SpaceshipTargetingPlugin;

impl Plugin for SpaceshipTargetingPlugin {
    fn build(&self, app: &mut App) {
        trace!("SpaceshipTargetingPlugin: build");

        app.init_resource::<TargetingSettings>();
        app.register_type::<TargetingSettings>();
        app.register_type::<LockSignature>();
        app.register_type::<SensorRange>();
        app.register_type::<RadarOccluder>();
        app.register_type::<TravelLock>();
        app.register_type::<CombatLock>();
        app.register_type::<RadarState>();
        app.register_type::<RadarSlot>();
        app.register_type::<ThreatContacts>();
        app.register_type::<WeaponsHot>();
        app.register_type::<LockFocus>();
        app.register_type::<ComponentLock>();
        app.add_message::<LockClearedToast>();
        app.add_message::<RadarLockAcquired>();
        app.add_message::<RadarRetargeted>();
        app.add_message::<RadarDenied>();
        app.add_message::<CombatLockDropped>();
        app.register_type::<CombatLockDrop>();

        // The state bundle rides the player marker wherever ships spawn
        // (observer-over-spawn-site).
        app.add_observer(insert_targeting_state);

        app.add_systems(
            Update,
            update_sensor_contacts
                // A restored lock must not latch the unsigned range before
                // the first fixed tick publishes the restored hull's signature.
                .run_if(|freeze: Option<Res<ClockFreeze>>| {
                    !ClockFreeze::is_resuming(freeze.as_deref())
                })
                .in_set(SensorContactSystems)
                .in_set(super::SpaceshipInputSystems),
        );
        app.add_systems(
            Update,
            (
                update_contacts_and_locks,
                update_radar_search,
                update_weapons_safety,
                enforce_safety_trigger_interrupt,
                tick_lock_focus,
                update_component_lock,
            )
                .chain()
                .in_set(SpaceshipTargetingSystems)
                .in_set(super::SpaceshipInputSystems)
                .after(SensorContactSystems),
        );
        app.add_observer(on_radar_start);
        app.add_observer(on_radar_commit);
        app.add_observer(on_radar_cancel);
        app.add_observer(on_lock_clear_tap);
        app.add_observer(on_component_cycle_next);
        app.add_observer(on_component_cycle_prev);
    }
}

/// Give every player ship root its targeting state the moment it is marked.
fn insert_targeting_state(add: On<Add<PlayerSpaceshipMarker>>, mut commands: Commands) {
    if let Ok(mut ship) = commands.get_entity(add.entity) {
        ship.insert(targeting_state());
    }
}
