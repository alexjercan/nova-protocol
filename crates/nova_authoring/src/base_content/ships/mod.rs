//! The base game's shipped craft and the ship CONTENT entries a scenario
//! spawns them by.
//!
//! Every one of them is BLOCK-BUILT: cells on a grid wearing a derived skin,
//! with no modelled part.
//!
//! A hull variant is a second CATALOG entry, not a spawn-time flag. Thinner
//! plating or a missing drive changes the section list, so it is authored once
//! here rather than patched at every spawn.

use bevy::prelude::*;
use nova_events::prelude::{Meters, Meters3};
use nova_scenario::prelude::{
    SectionId, SectionSource, ShipDesign, ShipDesignPrototype, ShipDesignSource, ShipLook,
    ShipVoice, SpaceshipSectionConfig, SpaceshipSectionConfigPatch,
};
use nova_ship::prelude::{
    AmmoCapacity, SectionConfigPatch, SectionKindPatch, TorpedoSectionConfigPatch,
    TurretSectionConfigPatch,
};

use super::{assets::BaseContentAssets, sections::torpedo_bay::LANCE_TORPEDO_SECTION_ID};

mod block;
mod props;
mod structure;

pub use block::{BLOCK_BRIDGE_SECTION_ID, LINE_WARSHIP_PDC_IDS, MINING_TUG_EMITTER_ID};
pub(crate) use block::{
    BLOCK_PORT_COLLAR_SECTION_ID, CONVOY_TRANSPORT_DAMAGED, CONVOY_TRANSPORT_LOST_IDS,
    DRIVE_PORT_SECTION_ID, DRIVE_STARBOARD_SECTION_ID, PICKET_GUN_SECTION_ID,
};

/// The industrial start hull: a work boat with a mining emitter on a bow
/// boom, a cargo intake and a flank collar. Unarmed.
pub const MINING_TUG_SHIP_ID: &str = "base/mining_tug";
/// The scavenger start hull: the biggest start hold, a cargo intake, one
/// point-defense mount, a mining emitter and a flank collar.
pub const SALVAGE_HAULER_SHIP_ID: &str = "base/salvage_hauler";
/// The transport start hull: a cab on a two-deck neck and a box hold of light
/// plate on five bell drives, a cargo intake, a flank collar, unarmed.
pub const LIGHT_FREIGHTER_SHIP_ID: &str = "base/light_freighter";
/// The bounty hunter start hull: two point-defense mounts and a cargo intake.
pub const INTERCEPTOR_SHIP_ID: &str = "base/interceptor";
/// The pirate start hull: two point-defense mounts and a cargo intake.
pub const RAIDER_SHIP_ID: &str = "base/raider";
/// The military start hull: two point-defense mounts, a torpedo bay, a cargo
/// intake and two collars on light plate.
pub const PATROL_PICKET_SHIP_ID: &str = "base/patrol_picket";
/// The tutorial range's hull: one nose point-defense mount on light plate.
/// Scenario-only, with no cargo intake.
pub const TRAINING_PICKET_SHIP_ID: &str = "base/training_picket";
/// The Line Warship class, the military goal: six point-defense mounts, a
/// railgun, two torpedo bays and two collars.
pub const LINE_WARSHIP_SHIP_ID: &str = "base/line_warship";
/// A yard-fitted freighter with its stern and drive gone: a derelict to dock
/// with.
pub const FREIGHTER_DERELICT_SHIP_ID: &str = "base/freighter_derelict";
/// The last ship of the convoy: a long, damaged civilian transport with two
/// collars, a cargo intake and four bell drives, unarmed. Scenario-only.
pub const CONVOY_TRANSPORT_SHIP_ID: &str = "base/convoy_transport";
/// The front half of a transport that broke in two: no computer or drive.
pub const CONVOY_WRECK_BOW_SHIP_ID: &str = "base/convoy_wreck_bow";
/// The back half of a transport that broke in two: dead drives, no computer.
pub const CONVOY_WRECK_STERN_SHIP_ID: &str = "base/convoy_wreck_stern";
/// A stripped bulk hauler to dock with: an open freight bed between a bow block
/// and an engine block, one collar, two dead drives. Scenario-only.
pub const BULK_HAULER_WRECK_SHIP_ID: &str = "base/bulk_hauler_wreck";
/// Loose debris plating: no computer, drive or gun.
pub const DEBRIS_PLATE_SHIP_ID: &str = "base/debris_plate";
/// Bare girders of a broken transport: no computer, drive or gun.
pub const DEBRIS_FRAME_SHIP_ID: &str = "base/debris_frame";
/// A corner torn out of a transport's hold: no computer, drive or gun.
pub const DEBRIS_HOLD_SHIP_ID: &str = "base/debris_hold";
/// A dead solar array, 170 m each way with a bay to fly through: no computer,
/// drive or gun.
pub const DERELICT_SOLAR_ARRAY_SHIP_ID: &str = "base/derelict_solar_array";
/// A broken tunnel of square girder frames, 90 m open inside: no computer,
/// drive or gun.
pub const DERELICT_STATION_FRAME_SHIP_ID: &str = "base/derelict_station_frame";

/// Every shipped block hull with its id and name, in stable
/// generated-content order.
fn blocks() -> [(&'static str, &'static str, block::BlockShip); 18] {
    [
        (MINING_TUG_SHIP_ID, "Mining Tug", block::mining_tug()),
        (
            SALVAGE_HAULER_SHIP_ID,
            "Salvage Hauler",
            block::salvage_hauler(),
        ),
        (
            LIGHT_FREIGHTER_SHIP_ID,
            "Light Freighter",
            block::light_freighter(),
        ),
        (INTERCEPTOR_SHIP_ID, "Interceptor", block::interceptor()),
        (RAIDER_SHIP_ID, "Raider", block::raider()),
        (
            PATROL_PICKET_SHIP_ID,
            "Patrol Picket",
            block::patrol_picket(),
        ),
        (
            TRAINING_PICKET_SHIP_ID,
            "Training Picket",
            block::training_picket(),
        ),
        (LINE_WARSHIP_SHIP_ID, "Line Warship", block::line_warship()),
        (
            FREIGHTER_DERELICT_SHIP_ID,
            "Light Freighter: Derelict",
            block::freighter_derelict(),
        ),
        (
            CONVOY_TRANSPORT_SHIP_ID,
            "Convoy Transport",
            block::convoy_transport(),
        ),
        (
            CONVOY_WRECK_BOW_SHIP_ID,
            "Convoy Transport: Broken Bow",
            block::convoy_wreck_bow(),
        ),
        (
            CONVOY_WRECK_STERN_SHIP_ID,
            "Convoy Transport: Broken Stern",
            block::convoy_wreck_stern(),
        ),
        (
            BULK_HAULER_WRECK_SHIP_ID,
            "Bulk Hauler: Derelict",
            block::bulk_hauler_wreck(),
        ),
        (DEBRIS_PLATE_SHIP_ID, "Debris Plate", block::debris_plate()),
        (
            DEBRIS_FRAME_SHIP_ID,
            "Debris: Torn Frame",
            block::debris_frame(),
        ),
        (
            DEBRIS_HOLD_SHIP_ID,
            "Debris: Torn Hold",
            block::debris_hold(),
        ),
        (
            DERELICT_SOLAR_ARRAY_SHIP_ID,
            "Solar Array: Derelict",
            structure::derelict_solar_array(),
        ),
        (
            DERELICT_STATION_FRAME_SHIP_ID,
            "Station Frame: Derelict",
            structure::derelict_station_frame(),
        ),
    ]
}

/// Every shipped ship, in stable generated-content order, with the shipped
/// voice. A spawn or a start role names the style it wears ([`look`],
/// [`hull_style`]).
pub(crate) fn ship_catalog(assets: &BaseContentAssets) -> Vec<ShipDesignPrototype> {
    let props = props::props().into_iter().map(|(id, name, design)| {
        let mut prop = block_ship(assets, id, name, design);
        prop.design.prop = true;
        prop
    });
    blocks()
        .into_iter()
        .map(|(id, name, design)| block_ship(assets, id, name, design))
        .chain(props)
        .collect()
}

/// Every shipped hull, ships and props.
fn shipped() -> impl Iterator<Item = (&'static str, &'static str, block::BlockShip)> {
    blocks().into_iter().chain(props::props())
}

/// The style the shipped ship `id` is built to wear.
///
/// # Panics
/// `id` is not a shipped ship.
pub(crate) fn hull_style(id: &str) -> &'static str {
    shipped()
        .find(|(ship, _, _)| *ship == id)
        .unwrap_or_else(|| panic!("'{id}' is not a shipped ship"))
        .2
        .style
}

/// Where `section` of the shipped ship `id` stands in the ship's own frame.
///
/// # Panics
/// `id` is not a shipped ship, or it has no such section.
pub(crate) fn section_offset(id: &str, section: &str) -> Meters3 {
    let design = shipped()
        .find(|(ship, _, _)| *ship == id)
        .unwrap_or_else(|| panic!("'{id}' is not a shipped ship"))
        .2;
    let part = design
        .sections()
        .into_iter()
        .find(|part| part.id == section)
        .unwrap_or_else(|| panic!("'{id}' has no section '{section}'"));
    // Engine boundary: a cell is one engine unit.
    Meters3::from_engine(part.position)
}

/// The id of every section of the shipped ship `id`, in the design's order.
///
/// # Panics
/// `id` is not a shipped ship.
pub(crate) fn section_ids(id: &str) -> Vec<SectionId> {
    shipped()
        .find(|(ship, _, _)| *ship == id)
        .unwrap_or_else(|| panic!("'{id}' is not a shipped ship"))
        .2
        .sections()
        .into_iter()
        .map(|part| part.id.into())
        .collect()
}

/// The look a spawn of the shipped ship `id` wears: the style its block hull
/// names ([`hull_style`]).
///
/// # Panics
/// `id` is not a shipped ship.
pub fn look(id: &str) -> ShipLook {
    ShipLook::styled(hull_style(id))
}

/// A spawn of one CATALOG design with this spawn's own section patches.
pub(crate) fn patched_design(
    id: &str,
    patches: impl IntoIterator<Item = (SectionId, SpaceshipSectionConfigPatch)>,
) -> ShipDesignSource {
    ShipDesignSource::Prototype {
        id: id.into(),
        section_patches: patches.into_iter().collect(),
    }
}

/// A ONE-OFF design, authored inline: a scripted battery that is a single tube,
/// a derelict that is five plates. Anything a second scenario would want gets a
/// catalog entry instead.
pub(crate) fn inline_design(sections: Vec<SpaceshipSectionConfig>) -> ShipDesignSource {
    ShipDesignSource::Inline(ShipDesign {
        sections,
        ..Default::default()
    })
}

/// The training picket with plates in the place of its two drives, for a level
/// where the loss of the gun alone neutralizes the ship.
pub(crate) fn picket_without_drives() -> ShipDesignSource {
    ShipDesignSource::Inline(ShipDesign {
        sections: block::training_picket().without_drives().sections(),
        ..Default::default()
    })
}

/// The torpedo tube of [`raider_with_tube`].
pub(crate) const RAIDER_TUBE_SECTION_ID: &str = "tube";

/// The raider with a lance torpedo tube on its nose, for a level that needs the
/// ship to launch one. The warhead is small: a hit tears plates off a freighter,
/// and the drives behind them stay. A stock one leaves the player adrift.
pub(crate) fn raider_with_tube() -> ShipDesignSource {
    let mut sections = block::raider().sections();
    sections.push(SpaceshipSectionConfig {
        id: RAIDER_TUBE_SECTION_ID.to_string(),
        // Two cells long, in front of the nose cell.
        position: Vec3::new(0.0, 0.0, -6.5),
        rotation: Quat::IDENTITY,
        source: SectionSource::Prototype {
            id: LANCE_TORPEDO_SECTION_ID.into(),
            patch: SectionConfigPatch {
                kind: Some(SectionKindPatch::Torpedo(TorpedoSectionConfigPatch {
                    blast_radius: Some(Meters(100.0)),
                    blast_damage: Some(80.0),
                    ..Default::default()
                })),
                ..Default::default()
            },
        },
    });
    inline_design(sections)
}

/// Every section id the training picket's catalog entry carries, plates
/// included, for content that modifies the whole hull at spawn rather than one
/// named part.
pub(crate) fn picket_section_ids() -> Vec<String> {
    block::training_picket()
        .sections()
        .into_iter()
        .map(|section| section.id)
        .collect()
}

/// One spawn-time patch aimed at a named section of the resolved design.
pub(crate) fn on_section(
    section: &str,
    patch: SpaceshipSectionConfigPatch,
) -> (SectionId, SpaceshipSectionConfigPatch) {
    (section.to_string(), patch)
}

/// A spawn patch that gives one section its own health and changes nothing
/// else about it.
pub(crate) fn section_health(health: f32) -> SpaceshipSectionConfigPatch {
    SpaceshipSectionConfigPatch {
        config: SectionConfigPatch {
            health: Some(health),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Put one section patch on a design source, whichever shape it has.
///
/// A prototype spawn carries the patch in its own spawn layer, over whatever
/// the catalog design says. An inline design has no spawn layer, so the patch
/// lands on the section itself - on its catalog reference when the section
/// names a prototype, and on the config when the section is written out in
/// full.
pub(crate) fn patched_section(
    design: ShipDesignSource,
    section: &str,
    patch: SpaceshipSectionConfigPatch,
) -> ShipDesignSource {
    match design {
        ShipDesignSource::Prototype {
            id,
            mut section_patches,
        } => {
            section_patches.insert(section.to_string(), patch);
            ShipDesignSource::Prototype {
                id,
                section_patches,
            }
        }
        ShipDesignSource::Inline(mut design) => {
            for entry in &mut design.sections {
                if entry.id != section {
                    continue;
                }
                if let Some(position) = patch.position {
                    entry.position = position;
                }
                if let Some(rotation) = patch.rotation {
                    entry.rotation = rotation;
                }
                match &mut entry.source {
                    SectionSource::Prototype {
                        patch: reference, ..
                    } => reference.clone_from(&patch.config),
                    SectionSource::Inline(config) => patch
                        .config
                        .apply(config)
                        .expect("a shipped inline patch names its own section's kind"),
                }
            }
            ShipDesignSource::Inline(design)
        }
    }
}

/// A spawn patch that gives one TURRET section its own magazine and changes
/// nothing else about it.
pub(crate) fn turret_magazine(rounds: u32) -> SpaceshipSectionConfigPatch {
    SpaceshipSectionConfigPatch {
        config: SectionConfigPatch {
            kind: Some(SectionKindPatch::Turret(TurretSectionConfigPatch {
                ammunition: Some(AmmoCapacity::Limited(rounds)),
                ..Default::default()
            })),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// A spawn patch that gives one TURRET section its own damage per hit and
/// changes nothing else about it.
pub(crate) fn turret_damage(damage: f32) -> SpaceshipSectionConfigPatch {
    SpaceshipSectionConfigPatch {
        config: SectionConfigPatch {
            kind: Some(SectionKindPatch::Turret(TurretSectionConfigPatch {
                bullet_damage: Some(damage),
                ..Default::default()
            })),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// The voice every shipped design carries. These sounds belong to the game
/// rather than to one hull, so they are authored once here.
pub(crate) fn default_voice(assets: &BaseContentAssets) -> ShipVoice {
    ShipVoice {
        collapse_sound: Some(assets.ship_collapse_sound.clone()),
        lock_on_sound: Some(assets.ship_lock_on_sound.clone()),
        lock_off_sound: Some(assets.ship_lock_off_sound.clone()),
        radar_deny_sound: Some(assets.ship_radar_deny_sound.clone()),
        radar_retarget_sound: Some(assets.ship_radar_retarget_sound.clone()),
        safety_on_sound: Some(assets.ship_safety_on_sound.clone()),
        warn_lock_sound: Some(assets.ship_warn_lock_sound.clone()),
        ammo_dry_sound: Some(assets.ship_ammo_dry_sound.clone()),
        warn_hull_sound: Some(assets.ship_warn_hull_sound.clone()),
        kill_confirm_sound: Some(assets.ship_kill_confirm_sound.clone()),
        torpedo_closing_sound: Some(assets.ship_torpedo_closing_sound.clone()),
        rcs_loop_sound: Some(assets.ship_rcs_loop_sound.clone()),
        ..ShipVoice::default()
    }
}

/// The waystation's hull, for the station catalog: the block hull with the
/// voice every shipped design carries.
pub(crate) fn waystation_hull(assets: &BaseContentAssets) -> ShipDesign {
    block_hull(assets, block::waystation())
}

/// A BLOCK hull as a design: its section list and the shipped voice.
fn block_hull(assets: &BaseContentAssets, design: block::BlockShip) -> ShipDesign {
    ShipDesign {
        sections: design.sections(),
        voice: default_voice(assets),
        prop: false,
    }
}

/// One catalog entry over a BLOCK hull.
fn block_ship(
    assets: &BaseContentAssets,
    id: &str,
    name: &str,
    design: block::BlockShip,
) -> ShipDesignPrototype {
    ShipDesignPrototype {
        id: id.into(),
        name: name.to_string(),
        design: block_hull(assets, design),
    }
}
