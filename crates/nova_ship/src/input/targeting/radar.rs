//! The live radar search: while the gesture is open, pick the body under the
//! screen centre and hold it for the dwell that commits it.

use avian3d::prelude::*;
use bevy::prelude::*;
use bevy_enhanced_input::prelude::*;
use nova_gameplay::prelude::*;

use super::gesture::RadarHoldInput;
use crate::{
    camera::{action_held, CombatInput},
    prelude::*,
};

/// How far from the screen centre a body may sit and still be under the
/// crosshair, as a share of the viewport half-height: 24 px on a 1080p
/// screen, about one degree at the default 45 degree field of view.
///
/// A ray alone threads past a skiff a few kilometres out, which is a few
/// pixels across, so a body whose live anchor projects inside this circle is
/// picked even when the ray misses its hull. Screen-relative, so the circle is
/// the same size at every resolution and zoom.
pub const RADAR_PICK_TOLERANCE: f32 = 0.045;

/// The wider circle the current candidate keeps, as a share of the viewport
/// half-height: twice the pick's. A hand holding a small far body near the
/// edge of the sight would otherwise drop it for a frame, and dropping the
/// candidate restarts the dwell.
const RADAR_HOLD_TOLERANCE: f32 = 2.0 * RADAR_PICK_TOLERANCE;

/// The radar search AND the live lock: while a [`RadarState`] exists (the hold
/// gesture is active), live-retarget the candidate to the body under the
/// screen centre ([`radar_pick`]). Once the hold crosses its threshold (the
/// action reports `Fired`), the destination slot is latched from the CURRENT
/// raised stance and written with the candidate every frame it resolves - the
/// lock is LIVE under the sweep; releasing merely stops the retargeting. A
/// `None` candidate never writes (keep-last), so the tap window (pre-Fired)
/// and an empty sweep both leave the slots alone. Lowering the weapons while
/// CTRL holds a combat search turns it into a travel search, that frame:
/// the combat candidate and its dwell are dropped, the travel pick earns its
/// own dwell, and the combat lock already held stays. Runs inside the
/// pause-gated input set, so a pause freezes the writes while the release
/// observers still tear the search down.
///
/// The stance is read off the RMB action, not [`WeaponsRaised`]: that flag is
/// derived in `NovaCameraSystems`, which runs after this set, so reading it
/// would latch or write the old slot on the frame RMB changes. The wheel reads
/// the action for the same reason.
#[expect(
    clippy::type_complexity,
    reason = "one query term per radar search input"
)]
pub(super) fn update_radar_search(
    centre: ScreenCentreRay,
    spatial: SpatialQuery,
    q_collider_of: Query<&ColliderOf>,
    time: Res<Time>,
    settings: Res<TargetingSettings>,
    q_hold: Query<&TriggerState, With<Action<RadarHoldInput>>>,
    q_combat: Query<&TriggerState, With<Action<CombatInput>>>,
    q_canisters: Query<(), With<CargoCanister>>,
    mut acquired_cue: MessageWriter<RadarLockAcquired>,
    mut retarget_cue: MessageWriter<RadarRetargeted>,
    mut spaceship: Query<
        (
            &SensorContacts,
            &mut RadarState,
            &mut TravelLock,
            &mut CombatLock,
        ),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
) {
    let hold_fired = q_hold.iter().any(|&state| state == TriggerState::Fired);
    let raised = action_held(&q_combat);
    for (contacts, mut radar, mut travel, mut combat) in &mut spaceship {
        if hold_fired && radar.engaged == Some(RadarSlot::Combat) && !raised {
            radar.engaged = Some(RadarSlot::Travel);
            radar.candidate = None;
            radar.dwell_target = None;
            radar.dwell_secs = 0.0;
            radar.dwell_needed = 0.0;
        }
        let Some(ray) = centre.ray() else {
            continue;
        };
        let origin = contacts.origin;
        let combat_pick =
            radar.engaged == Some(RadarSlot::Combat) || (radar.engaged.is_none() && raised);
        let is_canister = |entity| q_canisters.contains(entity);
        // The first hull the ray meets that belongs to a body the radar may
        // pick. Every other collider - the player's own hull, rounds in
        // flight, a body out of range - is transparent to the pick.
        let body_of = |collider| q_collider_of.get(collider).ok().map(|of| of.body);
        let hull_hit = spatial
            .cast_ray_predicate(
                ray.origin,
                ray.direction,
                f32::MAX,
                true,
                &SpatialQueryFilter::default(),
                &|collider| {
                    body_of(collider)
                        .and_then(|body| contacts.get(body))
                        .is_some_and(|contact| pickable(contact, combat_pick, is_canister))
                },
            )
            .and_then(|hit| body_of(hit.entity).map(|body| (body, hit.distance)));
        let picked = radar_pick(
            radar.candidate,
            &ray,
            hull_hit,
            contacts,
            combat_pick,
            is_canister,
        );
        if radar.candidate != picked {
            radar.candidate = picked;
        }

        // Tap window: nothing latches, nothing writes.
        if !hold_fired {
            continue;
        }
        let slot = *radar.engaged.get_or_insert({
            if raised {
                RadarSlot::Combat
            } else {
                RadarSlot::Travel
            }
        });
        let Some(candidate) = radar.candidate else {
            // Sweeping onto empty space cancels the in-progress acquisition
            // dwell; the committed lock keeps-last (nothing new commits).
            radar.dwell_target = None;
            radar.dwell_secs = 0.0;
            radar.dwell_needed = 0.0;
            continue;
        };

        // Acquisition dwell: charge a timer on the settled candidate; the
        // slot is written only once it completes. Moving to a DIFFERENT
        // candidate (or off, above) restarts the dwell - that is the cancel-
        // by-sweeping-off beat, and it means a re-designation must earn a
        // fresh dwell too, not just the first acquire.
        if radar.dwell_target != Some(candidate) {
            radar.dwell_target = Some(candidate);
            radar.dwell_secs = 0.0;
        }
        radar.dwell_secs += time.delta_secs();

        // Distance to the pending candidate drives the dwell curve (the
        // sensor pass already carries its world anchor).
        let distance = contacts
            .get(candidate)
            .map_or(0.0, |contact| contact.anchor.distance(origin));
        // 1.0 = the stealth/aspect extension seam (no such mechanic yet).
        let needed = lock_dwell_secs(distance, 1.0, &settings);
        // Cache it for the ring HUD's fill.
        radar.dwell_needed = needed;
        if radar.dwell_secs < needed {
            // Still charging: the ring fills, but nothing commits and the
            // previous lock (if any) holds under the sweep.
            continue;
        }

        // Dwell complete: hard-commit the slot (the write the instant path
        // used to do the moment a candidate settled).
        let changed = match slot {
            RadarSlot::Combat => {
                let changed = combat.0 != Some(candidate);
                if changed {
                    combat.0 = Some(candidate);
                }
                changed
            }
            RadarSlot::Travel => {
                let changed = travel.0 != Some(candidate);
                if changed {
                    travel.0 = Some(candidate);
                }
                changed
            }
        };
        if !radar.acquired {
            radar.acquired = true;
            acquired_cue.write(RadarLockAcquired {
                combat: slot == RadarSlot::Combat,
            });
        } else if changed {
            // A re-designation within the already-acquired gesture (the slot
            // moved to a NEW candidate, after its own dwell): the subtle
            // retarget tick, distinct from the once-per-gesture acquire above.
            retarget_cue.write(RadarRetargeted {
                combat: slot == RadarSlot::Combat,
            });
        }
        // dwell_secs stays >= needed: holding the same candidate re-runs this
        // block harmlessly (equality-skip, no cue); a new candidate resets it
        // above. This keeps the committed lock stable without re-firing.
    }
}

/// Whether the radar may offer `contact` at all: it needs the line (you
/// cannot designate what the radar cannot see), and a combat sweep never
/// offers a cargo canister.
fn pickable(contact: &SensorContact, combat: bool, is_canister: impl Fn(Entity) -> bool) -> bool {
    contact.sight == SightType::Clear && !(combat && is_canister(contact.entity))
}

/// The radar's pick rule: the NEAREST body under the screen centre.
///
/// A body is under it when the centre ray meets its hull (`hull_hit`, the
/// body and the hit distance, already restricted to [`pickable`] bodies), or
/// when its live anchor projects within [`RADAR_PICK_TOLERANCE`] of the
/// centre - [`RADAR_HOLD_TOLERANCE`] for the `current` candidate. Of those,
/// the one nearest the camera along the ray wins, so a ship crossing in front
/// of another takes the pick, as it takes the pixels. Nothing under the centre
/// drops the candidate (a release then commits nothing - the abort gesture).
///
/// Pure so the rule is unit-testable; the hull ray is the caller's.
fn radar_pick(
    current: Option<Entity>,
    ray: &CentreRay,
    hull_hit: Option<(Entity, f32)>,
    contacts: &SensorContacts,
    combat: bool,
    is_canister: impl Fn(Entity) -> bool,
) -> Option<Entity> {
    let beside = contacts
        .iter()
        .filter(|contact| pickable(contact, combat, &is_canister))
        .filter_map(|contact| {
            let (along, offset) = ray.screen_offset(contact.anchor)?;
            let tolerance = if current == Some(contact.entity) {
                RADAR_HOLD_TOLERANCE
            } else {
                RADAR_PICK_TOLERANCE
            };
            (offset <= tolerance).then_some((contact.entity, along))
        });
    hull_hit
        .into_iter()
        .chain(beside)
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
        .map(|(entity, _)| entity)
}

/// The acquisition dwell (seconds) a candidate at `distance` from the ship
/// needs before it hard-commits to its lock slot: the point-blank
/// [`TargetingSettings::lock_dwell_base`] plus a distance term that scales
/// linearly to [`TargetingSettings::lock_dwell_range_factor`] at
/// [`TargetingSettings::lock_dwell_reference_range`] and saturates beyond it,
/// all times `modifier` and clamped to `[min, max]`.
///
/// `modifier` is the stealth / aspect EXTENSION SEAM (a future "harder to lock
/// at a bad aspect" mechanic multiplies here); today the caller passes 1.0.
/// Pure so the curve is unit-testable.
pub(super) fn lock_dwell_secs(distance: f32, modifier: f32, settings: &TargetingSettings) -> f32 {
    let reach = if settings.lock_dwell_reference_range > 0.0 {
        (distance / settings.lock_dwell_reference_range).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let raw = settings.lock_dwell_base
        * (1.0 + settings.lock_dwell_range_factor * reach)
        * modifier.max(0.0);
    // `min.max(max)` guards the inspector case where the two knobs are set
    // out of order - `f32::clamp` panics if min > max.
    raw.clamp(
        settings.lock_dwell_min,
        settings.lock_dwell_min.max(settings.lock_dwell_max),
    )
}
