//! The ship's moving parts: the sounds a hull makes when it is not shooting.
//!
//! Doors - the retractable PDC housing, the torpedo bay's muzzle iris, the
//! cargo intake's accordion and the mining emitter's lids - and the intake's
//! drop and take. The seam is
//! deliberately the same as the weapons': the mechanism reports, content
//! authors the sound, and this module is the only place that turns the two
//! into a voice.
//!
//! Every cue plays at the mechanism, on its hull. The category sets the level
//! and the reach, and its repeat interval and voice cap hold per ship, so
//! three bays opening on one hull are one iris.

use bevy::prelude::*;
use nova_sound::prelude::*;

use crate::sections::{
    cargo_intake_section::{
        CargoCanisterEjected, CargoCanisterTaken, CargoIntakeDoorMoved,
        CargoIntakeSectionConfigHelper,
    },
    docking_section::{DockClamped, DockReleased, DockingSectionConfigHelper},
    mining_section::{MiningDoorsMoved, MiningSectionConfigHelper},
    torpedo_section::{TorpedoBayDoorsMoved, TorpedoSectionDoorSound},
    turret_section::{TurretSectionStowSounds, TurretStowDoorsMoved},
};

/// One machinery cue at `section`, which carries the voice's ship.
fn play_at(
    commands: &mut Commands,
    sound: Handle<AudioSource>,
    category: SoundCategoryType,
    section: Entity,
) {
    commands.trigger(PlaySound {
        sound,
        category,
        at: SoundAt::Entity(section),
    });
}

/// The housing servo, on the frame the lids are told to move.
///
/// AUTHORED-OR-SILENT per DIRECTION: a mount may voice its rise, its fold, both
/// or neither.
pub(super) fn on_stow_doors_play_sfx(
    moved: On<TurretStowDoorsMoved>,
    asset_server: Res<AssetServer>,
    q_sounds: Query<&TurretSectionStowSounds>,
    mut commands: Commands,
) {
    let turret = moved.entity;
    let Ok(sounds) = q_sounds.get(turret) else {
        return;
    };
    let authored = if moved.opening {
        &sounds.open
    } else {
        &sounds.close
    };
    let Some(handle) = authored.as_ref().map(|r| r.resolve(&asset_server)) else {
        return;
    };
    play_at(&mut commands, handle, SoundCategoryType::Machinery, turret);
}

/// The bay's muzzle iris, on the frame the petals are told to move.
///
/// ONE authored file for both directions, unlike the housing above: the iris is
/// one servo turning one way or the other, where the housing's rise and fold
/// are two mechanisms.
///
/// A doorless bay never reports, so the authored-or-silent test here is only
/// about a bay that HAS an iris and chose not to voice it.
pub(super) fn on_bay_doors_play_sfx(
    moved: On<TorpedoBayDoorsMoved>,
    asset_server: Res<AssetServer>,
    q_sounds: Query<&TorpedoSectionDoorSound>,
    mut commands: Commands,
) {
    let bay = moved.entity;
    let Some(handle) = q_sounds
        .get(bay)
        .ok()
        .and_then(|sound| sound.0.as_ref())
        .map(|r| r.resolve(&asset_server))
    else {
        return;
    };
    play_at(&mut commands, handle, SoundCategoryType::Machinery, bay);
}

/// The intake's door servo, on the frame the door is told to move. One
/// required file for both directions, like the bay's iris.
pub(super) fn on_intake_door_play_sfx(
    moved: On<CargoIntakeDoorMoved>,
    asset_server: Res<AssetServer>,
    q_intakes: Query<&CargoIntakeSectionConfigHelper>,
    mut commands: Commands,
) {
    let intake = moved.entity;
    let Ok(config) = q_intakes.get(intake) else {
        return;
    };
    play_at(
        &mut commands,
        config.door_sound.resolve(&asset_server),
        SoundCategoryType::Machinery,
        intake,
    );
}

/// The mining emitter's lids, on the frame they are told to move. Two
/// required files, one per direction, like the PDC housing's pair.
pub(super) fn on_mining_doors_play_sfx(
    moved: On<MiningDoorsMoved>,
    asset_server: Res<AssetServer>,
    q_emitters: Query<&MiningSectionConfigHelper>,
    mut commands: Commands,
) {
    let emitter = moved.entity;
    let Ok(config) = q_emitters.get(emitter) else {
        return;
    };
    let sound = if moved.opening {
        &config.door_open_sound
    } else {
        &config.door_close_sound
    };
    play_at(
        &mut commands,
        sound.resolve(&asset_server),
        SoundCategoryType::Machinery,
        emitter,
    );
}

/// A canister leaving the intake, at the intake.
pub(super) fn on_canister_ejected_play_sfx(
    ejected: On<CargoCanisterEjected>,
    asset_server: Res<AssetServer>,
    q_intakes: Query<&CargoIntakeSectionConfigHelper>,
    mut commands: Commands,
) {
    let intake = ejected.entity;
    let Ok(config) = q_intakes.get(intake) else {
        return;
    };
    play_at(
        &mut commands,
        config.eject_sound.resolve(&asset_server),
        SoundCategoryType::Machinery,
        intake,
    );
}

/// A canister taken into the hold, at the intake that took it.
pub(super) fn on_canister_taken_play_sfx(
    taken: On<CargoCanisterTaken>,
    asset_server: Res<AssetServer>,
    q_intakes: Query<&CargoIntakeSectionConfigHelper>,
    mut commands: Commands,
) {
    let intake = taken.entity;
    let Ok(config) = q_intakes.get(intake) else {
        return;
    };
    play_at(
        &mut commands,
        config.take_sound.resolve(&asset_server),
        SoundCategoryType::Pickup,
        intake,
    );
}

/// The clamp closing, at the port of the hull that pressed `DOCK`, the
/// frame the joint holds. AUTHORED-OR-SILENT: the port's own `clamp_sound`.
/// A request echoed on one frame plays once through the category's repeat
/// interval, which holds per hull.
pub(super) fn on_dock_clamped_play_sfx(
    clamped: On<DockClamped>,
    asset_server: Res<AssetServer>,
    q_ports: Query<&DockingSectionConfigHelper>,
    mut commands: Commands,
) {
    let port = clamped.entity;
    let Some(sound) = q_ports.get(port).ok().and_then(|c| c.clamp_sound.as_ref()) else {
        return;
    };
    play_at(
        &mut commands,
        sound.resolve(&asset_server),
        SoundCategoryType::Machinery,
        port,
    );
}

/// The clamp letting go, at the port of the hull that asked to be free.
/// AUTHORED-OR-SILENT: the port's own `release_sound`. The damage releases
/// never report, so they never reach here.
pub(super) fn on_dock_released_play_sfx(
    released: On<DockReleased>,
    asset_server: Res<AssetServer>,
    q_ports: Query<&DockingSectionConfigHelper>,
    mut commands: Commands,
) {
    let port = released.entity;
    let Some(sound) = q_ports
        .get(port)
        .ok()
        .and_then(|c| c.release_sound.as_ref())
    else {
        return;
    };
    play_at(
        &mut commands,
        sound.resolve(&asset_server),
        SoundCategoryType::Machinery,
        port,
    );
}
