//! What the saved frame showed and sounded besides the sim's own state:
//! every eased body as the frame drew it, the HUD's eases, the juice
//! throttle, the ammo reserve flashes, the objective chips' dwells, the map
//! contact codes, the loop cap's incumbents, the world one-shot voices, the
//! HUD notice slot with its waiting line, the pickup ticks and the radar
//! sight's open and fade. A Load
//! puts all of it back on its apply frame, so the first loaded frame draws
//! and sounds as the saved one did.
//!
//! Interface one-shots are the menu's own: the click that saved is the
//! pause menu's, and the Load plays its own click. They are not world
//! state, so the save keeps none.

use std::{collections::HashMap, time::Duration};

use avian3d::prelude::{RigidBody, Sensor};
use bevy::prelude::*;
use nova_events::prelude::EntityId;
use nova_gameplay::prelude::{
    DirectionalSphereOrbitState, ItemDesignId, JuiceThrottle, JuiceThrottleKey, MapContactCode,
    SavedTargetRef, SpaceshipRootMarker,
};
use nova_hud::prelude::{
    hud_notice_lines, restore_hud_notice_lines, AmmoReadoutReserveFlash, AmmoReadoutSection,
    AnchoredChipTarget, HudEmphasis, HudEmphasisEase, HudEmphasisKey, HudNoticeColumnMarker,
    HudNoticeCueType, HudNoticeLine, HudNoticeLineType, HudNoticeType, HudPickup,
    ObjectiveChipDwell, ObjectiveChipType, ObjectiveMarkerChipHudMarker, RadarSightMarker,
    ResumedObjectiveChip, RibbonShow, VelocityHudSource, VelocityHudTargetEntity,
};
use nova_ship::prelude::{
    fixed_overstep, restore_fixed_overstep, torpedo_drive, ShownBodyPose, TorpedoThrusterMarker,
};
use nova_sound::{
    prelude::{
        loop_incumbents, one_shot_voices, restore_loop_incumbents, restore_one_shot, OneShotState,
        SoundCategoryType, VoiceGroup, VoicePlace,
    },
    CueGroup,
};
use nova_world::prelude::{
    window_holds, CurrentSector, SectorRoot, SectorSnapshotError, WorldConfig,
};
use serde::{Deserialize, Serialize};

use super::{
    controls::{live_section, resolve_target, Faults, LiveRef},
    transients::live_by_id,
};
use crate::NovaLayeredWorld;

/// What the saved frame showed and sounded besides the sim's own state.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedShown {
    /// The fixed clock's overstep: how far every easing had blended, and
    /// when the next fixed step runs.
    pub overstep: Duration,
    /// Every eased body in the window as the frame drew it.
    pub bodies: Vec<SavedShownBody>,
    /// Every keyed HUD emphasis, in key order.
    pub emphasis: Vec<SavedEmphasis>,
    /// Every velocity and gravity sphere's place on its orbit.
    pub orbits: Vec<SavedOrbit>,
    /// Every ammo readout's reserve flash.
    pub reserve_flashes: Vec<SavedReserveFlash>,
    /// The hit and destruction cues inside their repeat interval.
    pub juice: Vec<SavedJuiceStamp>,
    /// Every world one-shot that plays or waits for its sink.
    pub one_shots: Vec<SavedOneShot>,
    /// Every objective chip's dwell.
    pub objective_chips: Vec<SavedObjectiveChip>,
    /// Every map contact's code. The Map mints a code in the order contacts
    /// come into sight, and the next one counts on from these.
    pub contact_codes: Vec<SavedContactCode>,
    /// The sound loops that held a slot under the loop cap, by owner.
    pub loop_incumbents: Vec<SavedLoopOwner>,
    /// Every line in the HUD notice column, oldest first.
    pub notices: Vec<SavedNotice>,
    /// The radar sight's open and fade; `None` while no HUD draws one.
    pub radar_sight: Option<SavedRadarSight>,
    /// The keybind ribbon's show window, fade included; `None` in a run with
    /// no HUD.
    pub ribbon: Option<RibbonShow>,
}

/// The radar sight at the screen centre: how long the search has held it
/// open, which sets its scale, and the release fade left.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedRadarSight {
    /// Seconds since the search opened; `None` while it is closed.
    pub held_secs: Option<f32>,
    /// Seconds of the release fade left.
    pub fade_secs: f32,
}

/// One line of the HUD notice queue. Its age sets the dwell left; its kind
/// sets its tone.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedNotice {
    /// What the line displays.
    pub line: SavedNoticeLineType,
    /// What sounds when it shows. A save of v0.19.0 has none: its lines all
    /// show already.
    #[serde(default)]
    pub cue: SavedNoticeCueType,
    /// Virtual seconds it has shown; zero while it waits.
    pub age_secs: f32,
    /// Virtual seconds it has waited.
    #[serde(default)]
    pub waited_secs: f32,
}

/// What sounds when a saved notice line shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SavedNoticeCueType {
    /// The notice cue.
    Notice,
    /// The payout sound.
    Payout,
    /// The new-objective cue.
    Objective,
    /// None.
    #[default]
    Silent,
}

/// The saved contents of a notice line, without its age.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum SavedNoticeLineType {
    /// A notice with preformatted text.
    Text {
        /// The main text.
        text: String,
        /// The dimmer tail, empty when absent.
        tail: String,
        /// What the text is about.
        kind: SavedNoticeType,
    },
    /// A pickup identified by item ID, not its displayed name.
    Pickup {
        /// The item the intake moved.
        item: ItemDesignId,
        /// The amount moved across merged takes.
        amount: u32,
        /// The hold count immediately after the newest take.
        hold_total: u32,
    },
}

/// What a saved text notice is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SavedNoticeType {
    /// The ship's or the place's news.
    Plain,
    /// A job or a goal step.
    Job,
    /// An objective that no spoken line gives.
    Objective,
    /// A completed objective, in a save of v0.19.0. A Load drops it: a
    /// completion no longer draws a line.
    #[serde(skip_serializing)]
    ObjectiveDone,
}

/// The owner of a sound loop: a body, a section on a ship, or the drive of a
/// torpedo.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum SavedLoopOwner {
    /// A body (a ship root, a torpedo).
    Body(SavedTargetRef),
    /// A section on a ship (a thruster).
    Section {
        /// The ship.
        ship: EntityId,
        /// The section.
        section: EntityId,
    },
    /// The drive of this torpedo. A torpedo's parts carry no id of their own.
    TorpedoDrive(SavedTargetRef),
}

/// One objective chip's dwell and look.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedObjectiveChip {
    /// The marked body.
    pub target: SavedTargetRef,
    /// The tag label the chip last opened for.
    pub label: Option<String>,
    /// Seconds the full chip still shows on a target in view.
    pub open_secs: f32,
    /// Seconds the target has been out of view; `None` while in view.
    pub away_secs: Option<f32>,
    /// Whether the chip drew the settled mark, not the full chip.
    pub mark: bool,
}

/// One map contact's code.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedContactCode {
    /// The contact.
    pub body: SavedTargetRef,
    /// Its code (`SELF`, `ENEMY-1`).
    pub code: String,
}

/// One eased body as the saved frame drew it.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedShownBody {
    /// The body.
    pub body: SavedTargetRef,
    /// What the frame showed of it.
    pub pose: ShownBodyPose,
}

/// One keyed HUD emphasis ([`HudEmphasisKey`]) as it stood.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedEmphasis {
    /// The node's key.
    pub key: String,
    /// Whether the driving situation was live.
    pub held: bool,
    /// Seconds left of a one-shot pop.
    pub one_shot_secs: f32,
    /// The eased 0..1 amount.
    pub amount: f32,
    /// Seconds a pulse had been continuously active.
    pub active_secs: f32,
}

/// Which quantity a saved sphere shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SavedOrbitSource {
    /// The body's velocity.
    Velocity,
    /// The pull of the body's dominant well.
    Gravity,
}

/// One velocity or gravity sphere's place on its orbit.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedOrbit {
    /// What the sphere shows.
    pub source: SavedOrbitSource,
    /// The body it reads.
    pub target: SavedTargetRef,
    /// Horizontal angle.
    pub theta: f32,
    /// Vertical angle.
    pub phi: f32,
}

/// One ammo readout's reserve flash.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedReserveFlash {
    /// The ship the weapon section is on.
    pub ship: EntityId,
    /// The weapon section the readout draws.
    pub section: EntityId,
    /// The presentation second the flash began; `None` for a flash that
    /// waits for the gauge to draw.
    pub started: Option<f32>,
}

/// Which juice cue a stamp throttles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SavedJuiceCue {
    /// A hit.
    Impact,
    /// A destruction.
    Destroy,
}

/// A saved juice cue group.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum SavedCueGroup {
    /// The body the cue happened on.
    Body(SavedTargetRef),
    /// The cell it happened in.
    Cell(IVec3),
}

/// One juice cue inside its repeat interval.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedJuiceStamp {
    /// The cue.
    pub cue: SavedJuiceCue,
    /// Its group.
    pub group: SavedCueGroup,
    /// The presentation second it last fired.
    pub at: f32,
}

/// Where a saved one-shot is heard from.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum SavedVoicePlace {
    /// A fixed world point.
    At(Vec3),
    /// A body, re-read every frame.
    Follow(SavedTargetRef),
}

/// What a saved world one-shot is counted with.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum SavedOneShotGroup {
    /// Everything on one body.
    Root(SavedTargetRef),
    /// A body that was gone at the save. No later sound counts with it.
    Gone,
    /// A world cell.
    Cell(IVec3),
}

/// One world one-shot that plays or waits for its sink.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedOneShot {
    /// The clip's asset path.
    pub sound: String,
    /// Its category.
    pub category: SoundCategoryType,
    /// Where it is heard from.
    pub place: SavedVoicePlace,
    /// What it is counted with.
    pub group: SavedOneShotGroup,
    /// Its intensity.
    pub intensity: f32,
    /// Its playback rate.
    pub rate: f32,
    /// The place in the clip.
    pub position: Duration,
    /// Real time since it started, which ranks it under the voice cap.
    pub age: Duration,
}

/// The bodies the apply frame put back, which [`settle_shown_bodies`] dates
/// in `Last` of it.
#[derive(Resource, Debug)]
pub(crate) struct ShownBodies(Vec<Entity>);

/// Whether `entity` stands in a cell that leaves the Load's window: a Load
/// streams only the window back, so nothing of it comes back.
pub(super) fn leaving_window(world: &World, entity: Entity) -> bool {
    let coord = world.resource::<CurrentSector>().0;
    let radius = world
        .resource::<WorldConfig<NovaLayeredWorld>>()
        .active_radius;
    world
        .get::<ChildOf>(entity)
        .and_then(|parent| world.get::<SectorRoot>(parent.parent()))
        .is_some_and(|cell| !window_holds(coord, radius, cell.0))
}

/// The saved key of `owner`, whose sound loop holds a slot under the loop cap.
///
/// # Errors
///
/// [`SectorSnapshotError::NoDurableId`] for an owner that is no body, no
/// section on a ship and no torpedo drive, and whatever `target` returns.
pub(super) fn saved_loop_owner(
    world: &World,
    owner: Entity,
    target: &impl Fn(&str, Entity) -> Result<SavedTargetRef, SectorSnapshotError>,
) -> Result<SavedLoopOwner, SectorSnapshotError> {
    if world.get::<RigidBody>(owner).is_some() {
        return Ok(SavedLoopOwner::Body(target("a sound loop's owner", owner)?));
    }
    let parent = world.get::<ChildOf>(owner).map(ChildOf::parent);
    if let Some(torpedo) = parent.filter(|_| world.get::<TorpedoThrusterMarker>(owner).is_some()) {
        return Ok(SavedLoopOwner::TorpedoDrive(target(
            "a drive sound's torpedo",
            torpedo,
        )?));
    }
    let ship = parent
        .filter(|&ship| world.get::<SpaceshipRootMarker>(ship).is_some())
        .ok_or_else(|| SectorSnapshotError::NoDurableId {
            label: format!("the sound loop owner {owner}"),
        })?;
    let ids = world
        .get::<EntityId>(ship)
        .zip(world.get::<EntityId>(owner));
    let Some((ship, section)) = ids else {
        return Err(SectorSnapshotError::NoDurableId {
            label: format!("the sound loop on section {owner}"),
        });
    };
    Ok(SavedLoopOwner::Section {
        ship: ship.clone(),
        section: section.clone(),
    })
}

/// What the frame shows and sounds now, frozen. `target` keys a body.
///
/// # Errors
///
/// [`SectorSnapshotError::NoDurableId`] for an eased body, a HUD sphere's
/// body or a sound's body with no durable key, for two HUD nodes with one
/// key and for a clip with no path. [`SectorSnapshotError::Unsettled`] from
/// `target`.
pub(super) fn freeze_shown(
    world: &World,
    target: &impl Fn(&str, Entity) -> Result<SavedTargetRef, SectorSnapshotError>,
) -> Result<SavedShown, SectorSnapshotError> {
    let mut bodies = Vec::new();
    for body in ShownBodyPose::eased_bodies(world) {
        // A sensor (a cargo intake's trigger) draws nothing, and its intake
        // stands it on the ship's pose again before the first tick.
        if leaving_window(world, body) || world.get::<Sensor>(body).is_some() {
            continue;
        }
        let Some(pose) = ShownBodyPose::capture(world, body) else {
            continue;
        };
        bodies.push(SavedShownBody {
            body: target("an eased body", body)?,
            pose,
        });
    }
    bodies.sort_by_cached_key(|body| format!("{:?}", body.body));

    let mut emphasis = Vec::new();
    if let Some(mut query) = world.try_query::<(&HudEmphasisKey, &HudEmphasis)>() {
        for (key, node) in query.iter(world) {
            let ease = node.ease();
            emphasis.push(SavedEmphasis {
                key: key.0.clone(),
                held: ease.held,
                one_shot_secs: ease.one_shot_secs,
                amount: ease.amount,
                active_secs: ease.active_secs,
            });
        }
    }
    emphasis.sort_by(|a, b| a.key.cmp(&b.key));
    if let Some(pair) = emphasis.windows(2).find(|pair| pair[0].key == pair[1].key) {
        return Err(SectorSnapshotError::NoDurableId {
            label: format!("two HUD nodes have the emphasis key '{}'", pair[0].key),
        });
    }

    let mut orbits = Vec::new();
    if let Some(mut query) = world.try_query::<(
        &VelocityHudSource,
        &VelocityHudTargetEntity,
        &DirectionalSphereOrbitState,
    )>() {
        for (source, body, state) in query.iter(world) {
            if world.get_entity(**body).is_err() {
                continue;
            }
            orbits.push(SavedOrbit {
                source: match source {
                    VelocityHudSource::Velocity => SavedOrbitSource::Velocity,
                    VelocityHudSource::Gravity => SavedOrbitSource::Gravity,
                },
                target: target("a HUD sphere's body", **body)?,
                theta: state.theta,
                phi: state.phi,
            });
        }
    }
    let orbit_key = |orbit: &SavedOrbit| format!("{:?} {:?}", orbit.source, orbit.target);
    orbits.sort_by_cached_key(orbit_key);
    if let Some(pair) = orbits
        .windows(2)
        .find(|pair| orbit_key(&pair[0]) == orbit_key(&pair[1]))
    {
        return Err(SectorSnapshotError::NoDurableId {
            label: format!(
                "two {:?} HUD spheres read {:?}",
                pair[0].source, pair[0].target
            ),
        });
    }

    let mut reserve_flashes = Vec::new();
    if let Some(mut query) = world.try_query::<(&AmmoReadoutSection, &AmmoReadoutReserveFlash)>() {
        for (section, flash) in query.iter(world) {
            let ids = world.get::<EntityId>(**section).zip(
                world
                    .get::<ChildOf>(**section)
                    .and_then(|parent| world.get::<EntityId>(parent.parent())),
            );
            let Some((section_id, ship_id)) = ids else {
                return Err(SectorSnapshotError::NoDurableId {
                    label: format!("the ammo readout of section {}", **section),
                });
            };
            reserve_flashes.push(SavedReserveFlash {
                ship: ship_id.clone(),
                section: section_id.clone(),
                started: match flash {
                    AmmoReadoutReserveFlash::Pending => None,
                    AmmoReadoutReserveFlash::Running { started } => Some(*started),
                },
            });
        }
    }
    reserve_flashes.sort_by(|a, b| (&a.ship.0, &a.section.0).cmp(&(&b.ship.0, &b.section.0)));

    let mut juice = Vec::new();
    if let Some(throttle) = world.get_resource::<JuiceThrottle>() {
        for (key, at) in throttle.stamps() {
            let (cue, group) = match key {
                JuiceThrottleKey::Impact(group) => (SavedJuiceCue::Impact, group),
                JuiceThrottleKey::Destroy(group) => (SavedJuiceCue::Destroy, group),
            };
            let group = match group {
                // No later cue groups with a despawned body.
                CueGroup::Body(body) if world.get_entity(body).is_err() => continue,
                CueGroup::Body(body) => SavedCueGroup::Body(target("a juice cue's body", body)?),
                CueGroup::Cell(cell) => SavedCueGroup::Cell(cell),
            };
            juice.push(SavedJuiceStamp { cue, group, at });
        }
    }
    juice.sort_by_cached_key(|stamp| format!("{:?} {:?}", stamp.cue, stamp.group));

    let mut one_shots = Vec::new();
    for voice in one_shot_voices(world) {
        let group = match voice.group {
            VoiceGroup::Ui => continue,
            VoiceGroup::Root(root) if world.get_entity(root).is_err() => SavedOneShotGroup::Gone,
            VoiceGroup::Root(root) => SavedOneShotGroup::Root(target("a sound's body", root)?),
            VoiceGroup::Cell(cell) => SavedOneShotGroup::Cell(cell),
        };
        let place = match voice.place {
            VoicePlace::Ui => continue,
            VoicePlace::At(point) => SavedVoicePlace::At(point),
            VoicePlace::Follow(body) => SavedVoicePlace::Follow(target("a sound's body", body)?),
        };
        let sound = world
            .get_resource::<AssetServer>()
            .and_then(|server| server.get_path(voice.sound.id()))
            .ok_or_else(|| SectorSnapshotError::NoDurableId {
                label: format!("the world sound {:?}", voice.sound),
            })?;
        one_shots.push(SavedOneShot {
            sound: sound.to_string(),
            category: voice.category,
            place,
            group,
            intensity: voice.intensity,
            rate: voice.rate,
            position: voice.position,
            age: voice.age,
        });
    }
    one_shots.sort_by_cached_key(|voice| format!("{voice:?}"));

    let mut objective_chips = Vec::new();
    if let Some(mut query) = world.try_query_filtered::<
        (&AnchoredChipTarget, &ObjectiveChipDwell, &ObjectiveChipType),
        With<ObjectiveMarkerChipHudMarker>,
    >() {
        for (body, dwell, shown) in query.iter(world) {
            if world.get_entity(**body).is_err() || leaving_window(world, **body) {
                continue;
            }
            objective_chips.push(SavedObjectiveChip {
                target: target("an objective chip's body", **body)?,
                label: dwell.label.clone(),
                open_secs: dwell.open_secs,
                away_secs: dwell.away_secs,
                mark: *shown == ObjectiveChipType::Mark,
            });
        }
    }
    objective_chips.sort_by_cached_key(|chip| format!("{:?}", chip.target));

    let mut contact_codes = Vec::new();
    if let Some(mut query) = world.try_query::<(Entity, &MapContactCode)>() {
        for (body, code) in query.iter(world) {
            if leaving_window(world, body) {
                continue;
            }
            contact_codes.push(SavedContactCode {
                body: target("a map contact", body)?,
                code: code.0.clone(),
            });
        }
    }
    contact_codes.sort_by(|a, b| a.code.cmp(&b.code));

    let mut incumbents = Vec::new();
    for owner in loop_incumbents(world) {
        let ship = world.get::<ChildOf>(owner).map(ChildOf::parent);
        if leaving_window(world, owner) || ship.is_some_and(|ship| leaving_window(world, ship)) {
            continue;
        }
        incumbents.push(saved_loop_owner(world, owner, target)?);
    }
    incumbents.sort_by_cached_key(|owner| format!("{owner:?}"));

    let notices = hud_notice_lines(world)
        .into_iter()
        .map(|line| SavedNotice {
            line: match line.line {
                HudNoticeLineType::Text { text, tail, kind } => SavedNoticeLineType::Text {
                    text,
                    tail,
                    kind: match kind {
                        HudNoticeType::Plain => SavedNoticeType::Plain,
                        HudNoticeType::Job => SavedNoticeType::Job,
                        HudNoticeType::Objective => SavedNoticeType::Objective,
                    },
                },
                HudNoticeLineType::Pickup(HudPickup {
                    item,
                    amount,
                    hold_total,
                }) => SavedNoticeLineType::Pickup {
                    item,
                    amount,
                    hold_total,
                },
            },
            cue: match line.cue {
                HudNoticeCueType::Notice => SavedNoticeCueType::Notice,
                HudNoticeCueType::Payout => SavedNoticeCueType::Payout,
                HudNoticeCueType::Objective => SavedNoticeCueType::Objective,
                HudNoticeCueType::Silent => SavedNoticeCueType::Silent,
            },
            age_secs: line.age_secs,
            waited_secs: line.waited_secs,
        })
        .collect();
    let mut sights = Vec::new();
    if let Some(mut query) = world.try_query::<&RadarSightMarker>() {
        sights.extend(query.iter(world).map(|sight| SavedRadarSight {
            held_secs: sight.held_secs,
            fade_secs: sight.fade_secs,
        }));
    }
    if sights.len() > 1 {
        return Err(SectorSnapshotError::NoDurableId {
            label: format!("{} radar sights stand", sights.len()),
        });
    }
    let radar_sight = sights.pop();

    Ok(SavedShown {
        overstep: fixed_overstep(world),
        bodies,
        emphasis,
        orbits,
        reserve_flashes,
        juice,
        one_shots,
        objective_chips,
        contact_codes,
        loop_incumbents: incumbents,
        notices,
        radar_sight,
        ribbon: world.get_resource::<RibbonShow>().copied(),
    })
}

/// The saved show resolved against the live window, ready to apply.
pub(super) struct ResolvedShown {
    shown: SavedShown,
    bodies: Vec<Option<LiveRef>>,
    orbits: Vec<Option<LiveRef>>,
    reserve_flashes: Vec<Option<Entity>>,
    juice: Vec<Option<LiveRef>>,
    one_shot_places: Vec<Option<LiveRef>>,
    one_shot_groups: Vec<Option<LiveRef>>,
    objective_chips: Vec<Option<LiveRef>>,
    contact_codes: Vec<Option<LiveRef>>,
    loop_incumbents: Vec<ResolvedLoopOwner>,
}

/// A saved sound loop owner in the live window.
enum ResolvedLoopOwner {
    Body(Option<LiveRef>),
    Section(Option<Entity>),
    TorpedoDrive(Option<LiveRef>),
}

/// Resolve every body the saved show names. A body not in the window yet
/// waits; an ambiguous key refuses.
pub(super) fn resolve_shown(
    world: &mut World,
    faults: &mut Faults,
    shown: &SavedShown,
) -> ResolvedShown {
    let bodies = shown
        .bodies
        .iter()
        .map(|body| resolve_target(world, faults, "an eased body", &body.body))
        .collect();
    let orbits = shown
        .orbits
        .iter()
        .map(|orbit| resolve_target(world, faults, "a HUD sphere's body", &orbit.target))
        .collect();
    let reserve_flashes = shown
        .reserve_flashes
        .iter()
        .map(|flash| {
            let found = live_by_id::<With<SpaceshipRootMarker>>(world, &flash.ship);
            let ship = faults.by_id("an ammo readout's ship", &flash.ship, found)?;
            live_section(world, ship, &flash.section)
                .map_err(|reason| faults.refuse(format!("an ammo readout: {reason}")))
                .ok()
        })
        .collect();
    let juice = shown
        .juice
        .iter()
        .map(|stamp| match &stamp.group {
            SavedCueGroup::Body(body) => resolve_target(world, faults, "a juice cue's body", body),
            SavedCueGroup::Cell(_) => None,
        })
        .collect();
    let one_shot_places = shown
        .one_shots
        .iter()
        .map(|voice| match &voice.place {
            SavedVoicePlace::Follow(body) => resolve_target(world, faults, "a sound's body", body),
            SavedVoicePlace::At(_) => None,
        })
        .collect();
    let one_shot_groups = shown
        .one_shots
        .iter()
        .map(|voice| match &voice.group {
            SavedOneShotGroup::Root(body) => resolve_target(world, faults, "a sound's body", body),
            SavedOneShotGroup::Gone | SavedOneShotGroup::Cell(_) => None,
        })
        .collect();
    let objective_chips = shown
        .objective_chips
        .iter()
        .map(|chip| resolve_target(world, faults, "an objective chip's body", &chip.target))
        .collect();
    let contact_codes = shown
        .contact_codes
        .iter()
        .map(|code| resolve_target(world, faults, "a map contact", &code.body))
        .collect();
    let loop_incumbents = shown
        .loop_incumbents
        .iter()
        .map(|owner| match owner {
            SavedLoopOwner::Body(body) => {
                ResolvedLoopOwner::Body(resolve_target(world, faults, "a sound loop's owner", body))
            }
            SavedLoopOwner::Section { ship, section } => {
                let found = live_by_id::<With<SpaceshipRootMarker>>(world, ship);
                let ship = faults.by_id("a sound loop's ship", ship, found);
                ResolvedLoopOwner::Section(ship.and_then(|ship| {
                    live_section(world, ship, section)
                        .map_err(|reason| faults.refuse(format!("a sound loop: {reason}")))
                        .ok()
                }))
            }
            SavedLoopOwner::TorpedoDrive(torpedo) => ResolvedLoopOwner::TorpedoDrive(
                resolve_target(world, faults, "a drive sound's torpedo", torpedo),
            ),
        })
        .collect();
    // The notice column spawns with the player ship's HUD, and it empties
    // while none stands: a line put back before it would be dropped.
    let mut hud = |what: &str, wanted: bool, live: bool| {
        if wanted && !live {
            faults.wait(format!("the {what} is not spawned yet"));
        }
    };
    let notice_column = world
        .query_filtered::<(), With<HudNoticeColumnMarker>>()
        .iter(world)
        .next()
        .is_some();
    hud(
        "HUD notice column",
        !shown.notices.is_empty(),
        notice_column,
    );
    let sight = world
        .query_filtered::<(), With<RadarSightMarker>>()
        .iter(world)
        .next()
        .is_some();
    hud("radar sight", shown.radar_sight.is_some(), sight);
    ResolvedShown {
        shown: shown.clone(),
        bodies,
        orbits,
        reserve_flashes,
        juice,
        one_shot_places,
        one_shot_groups,
        objective_chips,
        contact_codes,
        loop_incumbents,
    }
}

/// Put the saved show back. `spawned` are the saved transients this frame
/// spawned, in save order.
pub(super) fn apply_shown(world: &mut World, resolved: ResolvedShown, spawned: &[Entity]) {
    const RESOLVED: &str = "resolve_shown resolves every body the show names";
    let ResolvedShown {
        shown,
        bodies,
        orbits,
        reserve_flashes,
        juice,
        one_shot_places,
        one_shot_groups,
        objective_chips,
        contact_codes,
        loop_incumbents,
    } = resolved;

    restore_fixed_overstep(world, shown.overstep);
    let mut settled = Vec::with_capacity(bodies.len());
    for (saved, body) in shown.bodies.iter().zip(bodies) {
        let body = body.expect(RESOLVED).entity(spawned);
        saved.pose.restore(world, body);
        settled.push(body);
    }
    world.insert_resource(ShownBodies(settled));

    let eases: HashMap<&str, HudEmphasisEase> = shown
        .emphasis
        .iter()
        .map(|saved| {
            (
                saved.key.as_str(),
                HudEmphasisEase {
                    held: saved.held,
                    one_shot_secs: saved.one_shot_secs,
                    amount: saved.amount,
                    active_secs: saved.active_secs,
                },
            )
        })
        .collect();
    let mut found = 0;
    for (key, mut node) in world
        .query::<(&HudEmphasisKey, &mut HudEmphasis)>()
        .iter_mut(world)
    {
        if let Some(ease) = eases.get(key.0.as_str()) {
            node.set_ease(*ease);
            found += 1;
        }
    }
    if found != eases.len() {
        error!(
            "nova_world_base: {} of {} saved HUD emphasis keys have no live node",
            eases.len() - found,
            eases.len()
        );
    }

    let states: Vec<(VelocityHudSource, Entity, DirectionalSphereOrbitState)> = shown
        .orbits
        .iter()
        .zip(orbits)
        .map(|(saved, body)| {
            (
                match saved.source {
                    SavedOrbitSource::Velocity => VelocityHudSource::Velocity,
                    SavedOrbitSource::Gravity => VelocityHudSource::Gravity,
                },
                body.expect(RESOLVED).entity(spawned),
                DirectionalSphereOrbitState {
                    theta: saved.theta,
                    phi: saved.phi,
                },
            )
        })
        .collect();
    let mut found = 0;
    for (source, body, mut state) in world
        .query::<(
            &VelocityHudSource,
            &VelocityHudTargetEntity,
            &mut DirectionalSphereOrbitState,
        )>()
        .iter_mut(world)
    {
        if let Some((.., saved)) = states
            .iter()
            .find(|(saved_source, saved_body, _)| saved_source == source && *saved_body == **body)
        {
            *state = *saved;
            found += 1;
        }
    }
    if found != states.len() {
        error!(
            "nova_world_base: {} of {} saved HUD spheres have no live sphere",
            states.len() - found,
            states.len()
        );
    }

    let flashes: HashMap<Entity, AmmoReadoutReserveFlash> = shown
        .reserve_flashes
        .iter()
        .zip(reserve_flashes)
        .map(|(saved, section)| {
            (
                section.expect(RESOLVED),
                saved
                    .started
                    .map_or(AmmoReadoutReserveFlash::Pending, |started| {
                        AmmoReadoutReserveFlash::Running { started }
                    }),
            )
        })
        .collect();
    let readouts: Vec<(Entity, Entity)> = world
        .query::<(Entity, &AmmoReadoutSection)>()
        .iter(world)
        .map(|(readout, section)| (readout, **section))
        .collect();
    let mut found = 0;
    for (readout, section) in readouts {
        match flashes.get(&section) {
            Some(flash) => {
                world.entity_mut(readout).insert(*flash);
                found += 1;
            }
            None => {
                world
                    .entity_mut(readout)
                    .remove::<AmmoReadoutReserveFlash>();
            }
        }
    }
    if found != flashes.len() {
        error!(
            "nova_world_base: {} of {} saved reserve flashes have no live readout",
            flashes.len() - found,
            flashes.len()
        );
    }

    if let Some(mut throttle) = world.get_resource_mut::<JuiceThrottle>() {
        *throttle = JuiceThrottle::default();
        for (saved, body) in shown.juice.iter().zip(juice) {
            let group = match &saved.group {
                SavedCueGroup::Body(_) => CueGroup::Body(body.expect(RESOLVED).entity(spawned)),
                SavedCueGroup::Cell(cell) => CueGroup::Cell(*cell),
            };
            let key = match saved.cue {
                SavedJuiceCue::Impact => JuiceThrottleKey::Impact(group),
                SavedJuiceCue::Destroy => JuiceThrottleKey::Destroy(group),
            };
            throttle.stamp(key, saved.at);
        }
    }

    for ((saved, place), group) in shown
        .one_shots
        .iter()
        .zip(one_shot_places)
        .zip(one_shot_groups)
    {
        let sound = world
            .resource::<AssetServer>()
            .load::<bevy::audio::AudioSource>(saved.sound.clone());
        let place = match &saved.place {
            SavedVoicePlace::At(point) => VoicePlace::At(*point),
            SavedVoicePlace::Follow(_) => {
                VoicePlace::Follow(place.expect(RESOLVED).entity(spawned))
            }
        };
        let group = match &saved.group {
            SavedOneShotGroup::Root(_) => VoiceGroup::Root(group.expect(RESOLVED).entity(spawned)),
            // A group no live voice shares, as no live body is the gone one.
            SavedOneShotGroup::Gone => VoiceGroup::Root(Entity::PLACEHOLDER),
            SavedOneShotGroup::Cell(cell) => VoiceGroup::Cell(*cell),
        };
        restore_one_shot(
            world,
            OneShotState {
                sound,
                category: saved.category,
                place,
                group,
                intensity: saved.intensity,
                rate: saved.rate,
                position: saved.position,
                age: saved.age,
            },
        );
    }

    let chips: HashMap<Entity, (ObjectiveChipDwell, ObjectiveChipType)> = shown
        .objective_chips
        .iter()
        .zip(objective_chips)
        .map(|(saved, body)| {
            (
                body.expect(RESOLVED).entity(spawned),
                (
                    ObjectiveChipDwell {
                        label: saved.label.clone(),
                        open_secs: saved.open_secs,
                        away_secs: saved.away_secs,
                    },
                    if saved.mark {
                        ObjectiveChipType::Mark
                    } else {
                        ObjectiveChipType::Full
                    },
                ),
            )
        })
        .collect();
    let mut waiting: HashMap<Entity, _> = chips.clone();
    for (body, mut dwell, mut shown) in world
        .query_filtered::<(
            &AnchoredChipTarget,
            &mut ObjectiveChipDwell,
            &mut ObjectiveChipType,
        ), With<ObjectiveMarkerChipHudMarker>>()
        .iter_mut(world)
    {
        if let Some((saved_dwell, saved_shown)) = waiting.remove(&**body) {
            *dwell = saved_dwell;
            *shown = saved_shown;
        }
    }
    // A body whose tag lands after this frame grows its chip from the save.
    for (body, (dwell, shown)) in waiting {
        world
            .entity_mut(body)
            .insert(ResumedObjectiveChip { dwell, shown });
    }

    let codes: HashMap<Entity, String> = shown
        .contact_codes
        .iter()
        .zip(contact_codes)
        .map(|(saved, body)| (body.expect(RESOLVED).entity(spawned), saved.code.clone()))
        .collect();
    // A code the Load minted that the save does not hold goes: the Map mints
    // it again on the next pass, counting on from the saved codes.
    let minted: Vec<Entity> = world
        .query_filtered::<Entity, With<MapContactCode>>()
        .iter(world)
        .filter(|body| !codes.contains_key(body))
        .collect();
    for body in minted {
        world.entity_mut(body).remove::<MapContactCode>();
    }
    for (body, code) in codes {
        world.entity_mut(body).insert(MapContactCode(code));
    }

    let owners: Vec<Entity> = loop_incumbents
        .into_iter()
        .map(|owner| match owner {
            ResolvedLoopOwner::Body(body) => body.expect(RESOLVED).entity(spawned),
            ResolvedLoopOwner::Section(section) => section.expect(RESOLVED),
            ResolvedLoopOwner::TorpedoDrive(torpedo) => {
                torpedo_drive(world, torpedo.expect(RESOLVED).entity(spawned))
            }
        })
        .collect();
    restore_loop_incumbents(world, &owners);

    restore_hud_notice_lines(
        world,
        shown
            .notices
            .into_iter()
            .filter(|line| {
                !matches!(
                    line.line,
                    SavedNoticeLineType::Text {
                        kind: SavedNoticeType::ObjectiveDone,
                        ..
                    }
                )
            })
            .map(|line| HudNoticeLine {
                line: match line.line {
                    SavedNoticeLineType::Text { text, tail, kind } => HudNoticeLineType::Text {
                        text,
                        tail,
                        kind: match kind {
                            SavedNoticeType::Plain => HudNoticeType::Plain,
                            SavedNoticeType::Job => HudNoticeType::Job,
                            SavedNoticeType::Objective => HudNoticeType::Objective,
                            SavedNoticeType::ObjectiveDone => unreachable!("dropped above"),
                        },
                    },
                    SavedNoticeLineType::Pickup {
                        item,
                        amount,
                        hold_total,
                    } => HudNoticeLineType::Pickup(HudPickup {
                        item,
                        amount,
                        hold_total,
                    }),
                },
                cue: match line.cue {
                    SavedNoticeCueType::Notice => HudNoticeCueType::Notice,
                    SavedNoticeCueType::Payout => HudNoticeCueType::Payout,
                    SavedNoticeCueType::Objective => HudNoticeCueType::Objective,
                    SavedNoticeCueType::Silent => HudNoticeCueType::Silent,
                },
                age_secs: line.age_secs,
                waited_secs: line.waited_secs,
            })
            .collect(),
    );

    if let Some(saved) = shown.radar_sight {
        for mut sight in world.query::<&mut RadarSightMarker>().iter_mut(world) {
            *sight = RadarSightMarker {
                held_secs: saved.held_secs,
                fade_secs: saved.fade_secs,
            };
        }
    }

    if let Some(ribbon) = shown.ribbon {
        world.insert_resource(ribbon);
    }
}

/// Date every body the apply frame put back to the last easing
/// ([`ShownBodyPose::settle`]). Runs in `Last` of the apply frame.
pub(super) fn settle_shown_bodies(world: &mut World) {
    let Some(ShownBodies(bodies)) = world.remove_resource::<ShownBodies>() else {
        return;
    };
    for body in bodies {
        ShownBodyPose::settle(world, body);
    }
}
