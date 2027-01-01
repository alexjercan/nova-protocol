//! The base game's BLOCK fleet: hand-authored ships assembled from shipped
//! cube prototypes on a cell grid, wearing a derived skin.
//!
//! A block ship is a set of cells plus a handful of placed specials. It uses no
//! modelled part, so a hull is reproducible from this source alone. A cell
//! takes the hull's plate unless a zone names another hull prototype for it:
//! the freight cubes and tanks of the derelict freighter.
//!
//! The six start hulls are built from parts at advancement 0 only: the
//! starting station builds every one of those, so any section a starter
//! loses can be rebuilt there. The start-role lint refuses a part above 0.
//!
//! Every hull names the style its derived skin is clad with. See
//! `base_content::styles`.
//!
//! Cells are BUILD-GRID cells, the one authored coordinate that is not metric:
//! one cell is one world unit is 10 m. `-Z` is the bow, `+Z` the stern, `-X`
//! the port flank.
//!
//! Every crewed hull carries a docking port, `port_collar`, standing off its
//! port flank: every station service needs a dock. The patrol picket, the line
//! warship and the convoy transport carry a second, `starboard_collar`, so
//! losing one flank in a fight still leaves a hatch to dock by.

use std::collections::{HashMap, HashSet};

use bevy::prelude::*;
use nova_scenario::prelude::{SectionSource, SpaceshipSectionConfig};

use crate::base_content::{
    sections::{
        BASIC_CONTROLLER_SECTION_ID, BASIC_THRUSTER_SECTION_ID, CARGO_HULL_SECTION_ID,
        CARGO_INTAKE_SECTION_ID, DOCKING_PORT_SECTION_ID, LIGHT_HULL_SECTION_ID,
        MINING_BEAM_SECTION_ID, PDC_KINETIC_TURRET_SECTION_ID, RAILGUN_LANCE_SECTION_ID,
        REINFORCED_HULL_SECTION_ID, SOLAR_PANEL_SECTION_ID, TANK_HULL_SECTION_ID,
        TORPEDO_SECTION_ID, TRUSS_HULL_SECTION_ID, VECTOR_THRUSTER_SECTION_ID,
    },
    styles::{
        ARMOURED_STYLE_ID, CIVILIAN_STYLE_ID, INDUSTRIAL_STYLE_ID, PATROL_STYLE_ID,
        SALVAGE_STYLE_ID, SCRAP_STYLE_ID,
    },
};

/// The drive section ids the block fleet repeats: a pair on the beam, one on
/// the centreline, one above it, a pair on each quarter of a transom, one
/// vectoring drive on a transom, or the centre bell of a group of five.
/// Content that patches a drive names these.
pub(crate) const DRIVE_PORT_SECTION_ID: &str = "drive_port";
pub(crate) const DRIVE_STARBOARD_SECTION_ID: &str = "drive_starboard";
const DRIVE_CENTRE_SECTION_ID: &str = "drive_centre";
const DRIVE_DORSAL_SECTION_ID: &str = "drive_dorsal";
const DRIVE_PORT_DORSAL_SECTION_ID: &str = "drive_port_dorsal";
const DRIVE_STARBOARD_DORSAL_SECTION_ID: &str = "drive_starboard_dorsal";
const DRIVE_PORT_VENTRAL_SECTION_ID: &str = "drive_port_ventral";
const DRIVE_STARBOARD_VENTRAL_SECTION_ID: &str = "drive_starboard_ventral";
pub(crate) const MAIN_DRIVE_SECTION_ID: &str = "main_drive";

/// The second flight computer a hull heavier than one computer turns carries.
const CONTROL_AFT_SECTION_ID: &str = "control_aft";

/// How far a turret drops into its own cell to put its socket on the plate
/// below: the mount's one link point sits a quarter cell under its centre.
const TURRET_SEAT: Vec3 = Vec3::new(0.0, -0.25, 0.0);

/// The section id every block ship's main flight computer carries, so content
/// can harden or disable one bridge without knowing which hull it is on.
pub const BLOCK_BRIDGE_SECTION_ID: &str = "bridge";

/// The waystation's second flight computer, in the far corner of its lower
/// deck: a warhead from above or off the collar flank spends the station's
/// pool down to its floor before it reaches this one, so one torpedo cannot
/// take both computers and turn the station derelict.
const WAYSTATION_LOWER_BRIDGE_SECTION_ID: &str = "lower_bridge";

/// The port-flank docking collar every crewed block ship and the waystation
/// carry. Content that hardens, reads or shoots the hatch names this rather
/// than the hull it is bolted to.
pub const BLOCK_PORT_COLLAR_SECTION_ID: &str = "port_collar";
/// The starboard-flank docking collar the patrol picket, the line warship and
/// the convoy transport carry opposite their port collar.
pub(crate) const BLOCK_STARBOARD_COLLAR_SECTION_ID: &str = "starboard_collar";

/// The point-defense mount the patrol picket and the training picket carry on
/// the nose, so content that arms or disarms it names a section rather than a
/// hull.
pub(crate) const PICKET_GUN_SECTION_ID: &str = "pdc";

/// The line warship's point-defense mounts: dorsal fore, dorsal aft, then the
/// two ventral mounts. Content that sets a magazine per turret walks this.
pub const LINE_WARSHIP_PDC_IDS: [&str; 6] = [
    "pdc_forward_port",
    "pdc_forward_starboard",
    "pdc_aft_port",
    "pdc_aft_starboard",
    "pdc_ventral_port",
    "pdc_ventral_starboard",
];

const NOSE_TIP: &str = "nose_tip";
const BOW_PLATE_FORE: &str = "bow_plate_fore";
const BOW_PLATE_AFT: &str = "bow_plate_aft";
const KEEL_PLATE_FORE: &str = "keel_plate_fore";
const KEEL_PLATE_AFT: &str = "keel_plate_aft";
const FLANK_PLATE_UPPER: &str = "flank_plate_upper";
const FLANK_PLATE_FORE: &str = "flank_plate_fore";
const FLANK_PLATE_AFT: &str = "flank_plate_aft";
const QUARTER_PLATE: &str = "quarter_plate";
const CARGO_INTAKE_ID: &str = "cargo_intake";

/// The sections of the convoy transport that the raid tore away: the nose, two
/// plates of the port bow, two of the keel, three of the starboard flank, and
/// the port quarter with the drive on it. In an order that a yard can rebuild:
/// the drive mounts on the quarter plate.
pub(crate) const CONVOY_TRANSPORT_LOST_IDS: [&str; 10] = [
    NOSE_TIP,
    BOW_PLATE_FORE,
    BOW_PLATE_AFT,
    KEEL_PLATE_FORE,
    KEEL_PLATE_AFT,
    FLANK_PLATE_UPPER,
    FLANK_PLATE_FORE,
    FLANK_PLATE_AFT,
    QUARTER_PLATE,
    DRIVE_PORT_DORSAL_SECTION_ID,
];

const BREACH_EDGE: &str = "breach_edge";
const BREACH_FLOOR: &str = "breach_floor";
const BREACH_GIRDER_UPPER: &str = "breach_girder_upper";
const BREACH_GIRDER_LOWER: &str = "breach_girder_lower";
const FLANK_GIRDER: &str = "flank_girder";
const FLANK_EDGE: &str = "flank_edge";
const BOW_EDGE: &str = "bow_edge";
const CAB_PLATE: &str = "cab_plate";
const BOW_SIDE: &str = "bow_side";
const HOLD_SIDE_FORE: &str = "hold_side_fore";
const HOLD_SIDE_AFT: &str = "hold_side_aft";
const HOLD_ROOF: &str = "hold_roof";
const TRANSOM_PLATE: &str = "transom_plate";

/// The sections of the convoy transport that the raid damaged, and the share of
/// its health that each has left. The drive, the intake and the flight computer
/// in the breach throw sparks; plates and girders crack.
pub(crate) const CONVOY_TRANSPORT_DAMAGED: [(&str, f32); 16] = [
    (DRIVE_STARBOARD_VENTRAL_SECTION_ID, 0.35),
    (CARGO_INTAKE_ID, 0.5),
    (CONTROL_AFT_SECTION_ID, 0.4),
    (BREACH_EDGE, 0.25),
    (BREACH_FLOOR, 0.45),
    (BREACH_GIRDER_UPPER, 0.4),
    (BREACH_GIRDER_LOWER, 0.3),
    (FLANK_GIRDER, 0.35),
    (FLANK_EDGE, 0.45),
    (BOW_EDGE, 0.55),
    (CAB_PLATE, 0.6),
    (BOW_SIDE, 0.35),
    (HOLD_SIDE_FORE, 0.3),
    (HOLD_SIDE_AFT, 0.45),
    (HOLD_ROOF, 0.4),
    (TRANSOM_PLATE, 0.3),
];

/// The mining tug's emitter, at the tip of its bow boom.
pub const MINING_TUG_EMITTER_ID: &str = "mining_beam";

/// The hull side a flank collar opens on.
#[derive(Clone, Copy)]
enum FlankType {
    /// World `-X`.
    Port,
    /// World `+X`.
    Starboard,
}

/// One placed part that is not a plain hull cell. A special whose position
/// lands exactly on a cell REPLACES that cell; one placed off the grid (a
/// turret seated on a face, a drive standing off the transom) is added beside
/// it.
#[derive(Clone)]
pub(super) struct Special {
    id: String,
    prototype: &'static str,
    position: Vec3,
    rotation: Quat,
}

/// A block hull: its cells, its specials, the plate every unclaimed cell is
/// built from, the zones that build some cells from another hull prototype,
/// and the style its skin wears.
pub(super) struct BlockShip {
    pub(super) cells: Vec<IVec3>,
    pub(super) specials: Vec<Special>,
    /// The prototype every plain cell outside a zone takes.
    pub(super) plate: &'static str,
    /// Hull prototypes for listed cells, in place of `plate`. A zone cell
    /// that is not in `cells` is an authoring error the tests refuse.
    pub(super) zones: Vec<(&'static str, Vec<IVec3>)>,
    pub(super) style: &'static str,
}

/// The industrial start, a pusher: a four-cell boom off the bow with the
/// mining emitter at its tip, a three-wide body of light plate with the cargo
/// intake on its fore deck and the cab on its aft deck, and three bell drives
/// in a triangle: one on each quarter at keel level and one behind the cab.
///
/// The boom puts the emitter a hull length ahead of the body, so the beam
/// lane and the rock it cuts sit clear of the plating. The dorsal bell lifts
/// the thrust line to the height the intake and the cab lift the centre of
/// mass to.
pub(super) fn mining_tug() -> BlockShip {
    BlockShip {
        cells: union(vec![
            block(IVec3::new(0, 0, -5), IVec3::new(1, 1, 4)),
            block(IVec3::new(-1, 0, -1), IVec3::new(3, 1, 4)),
            block(IVec3::new(-1, 1, 1), IVec3::new(3, 1, 2)),
        ]),
        specials: vec![
            cell_part(
                BLOCK_BRIDGE_SECTION_ID,
                BASIC_CONTROLLER_SECTION_ID,
                IVec3::new(0, 1, 1),
            ),
            cell_part(
                MINING_TUG_EMITTER_ID,
                MINING_BEAM_SECTION_ID,
                IVec3::new(0, 0, -6),
            ),
            door_up_intake("cargo_intake", Vec3::new(0.0, 1.0, -0.5)),
            cell_part(
                DRIVE_PORT_SECTION_ID,
                BASIC_THRUSTER_SECTION_ID,
                IVec3::new(-1, 0, 3),
            ),
            cell_part(
                DRIVE_STARBOARD_SECTION_ID,
                BASIC_THRUSTER_SECTION_ID,
                IVec3::new(1, 0, 3),
            ),
            cell_part(
                DRIVE_DORSAL_SECTION_ID,
                BASIC_THRUSTER_SECTION_ID,
                IVec3::new(0, 1, 3),
            ),
            flank_collar(
                BLOCK_PORT_COLLAR_SECTION_ID,
                FlankType::Port,
                IVec3::new(-2, 0, -1),
            ),
        ],
        plate: LIGHT_HULL_SECTION_ID,
        zones: vec![],
        style: INDUSTRIAL_STYLE_ID,
    }
}

/// The scavenger start: a forked bow of two three-cell prongs on a crossbar,
/// a flat work deck with the cargo intake on it, and a tall block aft that
/// holds the bridge, one point-defense mount on its roof and five bell drives
/// on its transom: one at each corner and one in the centre. The mining
/// emitter stands in the crossbar and fires down the gap between the prongs.
/// The second computer sits inboard of the centre bell.
///
/// The gap is three cells wide: a hull cell beside the emitter's lane would
/// put a plate across it.
///
/// The biggest hold of the start hulls: salvage is bulky and the hauler has
/// to bring it home.
pub(super) fn salvage_hauler() -> BlockShip {
    BlockShip {
        cells: union(vec![
            // The prongs, then the crossbar they stand on.
            block(IVec3::new(-2, 0, -6), IVec3::new(1, 1, 3)),
            block(IVec3::new(2, 0, -6), IVec3::new(1, 1, 3)),
            block(IVec3::new(-2, 0, -3), IVec3::new(5, 1, 1)),
            // The work deck and the keel under its aft half.
            block(IVec3::new(-1, 0, -2), IVec3::new(3, 1, 6)),
            block(IVec3::new(-1, -1, 0), IVec3::new(3, 1, 4)),
            vec![IVec3::new(0, -1, -1)],
            // The bridge block, its front stepped back a cell per deck.
            block(IVec3::new(-1, 1, 1), IVec3::new(3, 1, 3)),
            block(IVec3::new(-1, 2, 2), IVec3::new(3, 1, 2)),
        ]),
        specials: vec![
            cell_part(
                BLOCK_BRIDGE_SECTION_ID,
                BASIC_CONTROLLER_SECTION_ID,
                IVec3::new(0, 2, 2),
            ),
            cell_part(
                CONTROL_AFT_SECTION_ID,
                BASIC_CONTROLLER_SECTION_ID,
                IVec3::new(0, 0, 2),
            ),
            cell_part("mining_beam", MINING_BEAM_SECTION_ID, IVec3::new(0, 0, -3)),
            door_up_intake("cargo_intake", Vec3::new(0.0, 1.0, -0.5)),
            turret("pdc_dorsal", IVec3::new(0, 3, 3)),
            cell_part(
                DRIVE_CENTRE_SECTION_ID,
                BASIC_THRUSTER_SECTION_ID,
                IVec3::new(0, 0, 4),
            ),
            cell_part(
                DRIVE_PORT_DORSAL_SECTION_ID,
                BASIC_THRUSTER_SECTION_ID,
                IVec3::new(-1, 1, 4),
            ),
            cell_part(
                DRIVE_STARBOARD_DORSAL_SECTION_ID,
                BASIC_THRUSTER_SECTION_ID,
                IVec3::new(1, 1, 4),
            ),
            cell_part(
                DRIVE_PORT_VENTRAL_SECTION_ID,
                BASIC_THRUSTER_SECTION_ID,
                IVec3::new(-1, -1, 4),
            ),
            cell_part(
                DRIVE_STARBOARD_VENTRAL_SECTION_ID,
                BASIC_THRUSTER_SECTION_ID,
                IVec3::new(1, -1, 4),
            ),
            flank_collar(
                BLOCK_PORT_COLLAR_SECTION_ID,
                FlankType::Port,
                IVec3::new(-3, 0, -3),
            ),
        ],
        plate: LIGHT_HULL_SECTION_ID,
        zones: vec![],
        style: SALVAGE_STYLE_ID,
    }
}

/// The transport start: a one-cell nose, a neck one cell wide and two decks
/// high with the cab on its fore end, a three-wide, two-deck box hold five
/// cells long with the cargo intake on its roof, and a two-deck drive pod on
/// each quarter. Five bell drives: two on each pod and `main_drive` high on
/// the hold's transom between them. Unarmed.
///
/// The neck is two decks so that no one cell carries the cab: the bridge
/// links down to the lower deck and aft to the upper one, and each deck
/// reaches the hold on its own.
///
/// The port collar stands at the hold's fore corner, on the cell the
/// [`freighter_derelict`]'s stands on: the rescue docks on the wreck with the
/// berth it would fly for the whole ship.
pub(super) fn light_freighter() -> BlockShip {
    BlockShip {
        cells: union(vec![
            // The nose and the neck's lower deck, then its upper deck. The
            // cab is the bridge, a cell back from the nose.
            block(IVec3::new(0, 0, -5), IVec3::new(1, 1, 3)),
            block(IVec3::new(0, 1, -4), IVec3::new(1, 1, 2)),
            // The hold, then the pods.
            block(IVec3::new(-1, 0, -2), IVec3::new(3, 2, 5)),
            block(IVec3::new(-2, 0, 2), IVec3::new(1, 2, 1)),
            block(IVec3::new(2, 0, 2), IVec3::new(1, 2, 1)),
        ]),
        specials: vec![
            cell_part(
                BLOCK_BRIDGE_SECTION_ID,
                BASIC_CONTROLLER_SECTION_ID,
                IVec3::new(0, 1, -4),
            ),
            cell_part(
                CONTROL_AFT_SECTION_ID,
                BASIC_CONTROLLER_SECTION_ID,
                IVec3::new(0, 0, 1),
            ),
            flank_collar(
                BLOCK_PORT_COLLAR_SECTION_ID,
                FlankType::Port,
                IVec3::new(-2, 0, -2),
            ),
            door_up_intake("cargo_intake", Vec3::new(0.0, 2.0, 0.5)),
            cell_part(
                MAIN_DRIVE_SECTION_ID,
                BASIC_THRUSTER_SECTION_ID,
                IVec3::new(0, 1, 3),
            ),
            cell_part(
                DRIVE_PORT_DORSAL_SECTION_ID,
                BASIC_THRUSTER_SECTION_ID,
                IVec3::new(-2, 1, 3),
            ),
            cell_part(
                DRIVE_STARBOARD_DORSAL_SECTION_ID,
                BASIC_THRUSTER_SECTION_ID,
                IVec3::new(2, 1, 3),
            ),
            cell_part(
                DRIVE_PORT_VENTRAL_SECTION_ID,
                BASIC_THRUSTER_SECTION_ID,
                IVec3::new(-2, 0, 3),
            ),
            cell_part(
                DRIVE_STARBOARD_VENTRAL_SECTION_ID,
                BASIC_THRUSTER_SECTION_ID,
                IVec3::new(2, 0, 3),
            ),
        ],
        plate: LIGHT_HULL_SECTION_ID,
        zones: vec![],
        style: CIVILIAN_STYLE_ID,
    }
}

/// The convoy transport before the raid: a one-cell nose, a low cab deck, a
/// two-deck passenger hold eleven cells long and a keel under its aft half.
fn transport_cells() -> Vec<IVec3> {
    union(vec![
        vec![IVec3::new(0, 0, -9)],
        block(IVec3::new(-1, 0, -8), IVec3::new(3, 1, 2)),
        vec![IVec3::new(0, 1, -7)],
        block(IVec3::new(-1, 0, -6), IVec3::new(3, 2, 11)),
        block(IVec3::new(-1, -1, -2), IVec3::new(3, 1, 7)),
    ])
}

/// The last ship of the convoy: a long civilian transport with a collar on
/// each flank, a cargo intake on its roof and four bell drives, one on each
/// corner of the transom. Unarmed.
///
/// It came through a raid. The hold is torn open on the port quarter, through
/// both decks, and on top to starboard, and the drive in the middle of the
/// transom was shot off. The design is what a yard can build again. A spawn that
/// shows the raid names [`CONVOY_TRANSPORT_LOST_IDS`] as destroyed and
/// [`CONVOY_TRANSPORT_DAMAGED`] as damaged. Trusses stand where the plating was
/// torn away: a truss mates only fore and aft, so the derived skin cannot clad
/// its sides and the girders stay open.
pub(super) fn convoy_transport() -> BlockShip {
    let girders = vec![
        // The breach on the port quarter, two decks high.
        IVec3::new(-1, 1, 2),
        IVec3::new(-1, 1, 3),
        IVec3::new(-1, 0, 2),
        IVec3::new(-1, 0, 3),
        // The open starboard quarter, between two whole cells.
        IVec3::new(1, 1, 2),
        IVec3::new(1, 1, 3),
        // Broken ends: the port bow, the keel, and the lost drive's mount.
        IVec3::new(-1, 1, -4),
        IVec3::new(0, -1, -3),
        IVec3::new(-1, -1, 0),
        IVec3::new(-1, -1, 2),
        IVec3::new(0, 0, 5),
    ];
    let plate = |id, cell| cell_part(id, LIGHT_HULL_SECTION_ID, cell);
    let girder = |id, cell| cell_part(id, TRUSS_HULL_SECTION_ID, cell);
    BlockShip {
        cells: union(vec![transport_cells(), girders.clone()]),
        specials: vec![
            plate(NOSE_TIP, IVec3::new(0, 0, -9)),
            plate(BOW_PLATE_FORE, IVec3::new(-1, 1, -6)),
            plate(BOW_PLATE_AFT, IVec3::new(-1, 1, -5)),
            plate(KEEL_PLATE_FORE, IVec3::new(-1, -1, -2)),
            plate(KEEL_PLATE_AFT, IVec3::new(-1, -1, 1)),
            plate(FLANK_PLATE_UPPER, IVec3::new(1, 1, 1)),
            plate(FLANK_PLATE_FORE, IVec3::new(1, 0, 0)),
            plate(FLANK_PLATE_AFT, IVec3::new(1, 0, 1)),
            plate(QUARTER_PLATE, IVec3::new(-1, 1, 4)),
            plate(BREACH_EDGE, IVec3::new(-1, 1, 1)),
            plate(BREACH_FLOOR, IVec3::new(-1, 0, 4)),
            girder(BREACH_GIRDER_UPPER, IVec3::new(-1, 1, 2)),
            girder(BREACH_GIRDER_LOWER, IVec3::new(-1, 0, 2)),
            girder(FLANK_GIRDER, IVec3::new(1, 1, 2)),
            plate(FLANK_EDGE, IVec3::new(1, 0, 2)),
            plate(BOW_EDGE, IVec3::new(0, 1, -5)),
            plate(CAB_PLATE, IVec3::new(1, 0, -7)),
            plate(BOW_SIDE, IVec3::new(-1, 0, -7)),
            plate(HOLD_SIDE_FORE, IVec3::new(-1, 0, -2)),
            plate(HOLD_SIDE_AFT, IVec3::new(-1, 0, 0)),
            plate(HOLD_ROOF, IVec3::new(-1, 1, -2)),
            plate(TRANSOM_PLATE, IVec3::new(1, 1, 4)),
            cell_part(
                BLOCK_BRIDGE_SECTION_ID,
                BASIC_CONTROLLER_SECTION_ID,
                IVec3::new(0, 1, -7),
            ),
            cell_part(
                "control_mid",
                BASIC_CONTROLLER_SECTION_ID,
                IVec3::new(0, 0, -2),
            ),
            cell_part(
                CONTROL_AFT_SECTION_ID,
                BASIC_CONTROLLER_SECTION_ID,
                IVec3::new(0, 0, 3),
            ),
            door_up_intake(CARGO_INTAKE_ID, Vec3::new(0.0, 2.0, 0.5)),
            flank_collar(
                BLOCK_PORT_COLLAR_SECTION_ID,
                FlankType::Port,
                IVec3::new(-2, 0, -4),
            ),
            flank_collar(
                BLOCK_STARBOARD_COLLAR_SECTION_ID,
                FlankType::Starboard,
                IVec3::new(2, 0, -4),
            ),
            cell_part(
                DRIVE_PORT_DORSAL_SECTION_ID,
                BASIC_THRUSTER_SECTION_ID,
                IVec3::new(-1, 1, 5),
            ),
            cell_part(
                DRIVE_STARBOARD_DORSAL_SECTION_ID,
                BASIC_THRUSTER_SECTION_ID,
                IVec3::new(1, 1, 5),
            ),
            cell_part(
                DRIVE_PORT_VENTRAL_SECTION_ID,
                BASIC_THRUSTER_SECTION_ID,
                IVec3::new(-1, -1, 5),
            ),
            cell_part(
                DRIVE_STARBOARD_VENTRAL_SECTION_ID,
                BASIC_THRUSTER_SECTION_ID,
                IVec3::new(1, -1, 5),
            ),
        ],
        plate: LIGHT_HULL_SECTION_ID,
        zones: vec![(TRUSS_HULL_SECTION_ID, girders)],
        style: CIVILIAN_STYLE_ID,
    }
}

/// The front half of a [`convoy_transport`] that broke in two. The starboard
/// side is gone down to the keel, the roof is a row of bare girders, and long
/// girders stand out of the break. No computer, no drive.
pub(super) fn convoy_wreck_bow() -> BlockShip {
    let girders = vec![
        // The open side and roof, between cells that are left.
        IVec3::new(1, 0, -5),
        IVec3::new(0, 1, -5),
        IVec3::new(0, 1, -4),
        IVec3::new(-1, 1, -4),
        // Out of the break.
        IVec3::new(-1, 0, -2),
        IVec3::new(-1, 0, -1),
        IVec3::new(-1, 0, 0),
        IVec3::new(0, 1, -2),
        IVec3::new(0, 1, -1),
        IVec3::new(1, 0, -2),
    ];
    let bow = transport_cells()
        .into_iter()
        .filter(|cell| cell.z < -2 && cell.y >= 0)
        .collect();
    BlockShip {
        cells: carve(
            union(vec![bow, girders.clone()]),
            &[
                IVec3::new(1, 0, -8),
                IVec3::new(0, 1, -7),
                IVec3::new(1, 1, -6),
                IVec3::new(1, 1, -5),
                IVec3::new(1, 1, -4),
                IVec3::new(1, 1, -3),
                IVec3::new(-1, 1, -3),
            ],
        ),
        specials: vec![],
        plate: LIGHT_HULL_SECTION_ID,
        zones: vec![(TRUSS_HULL_SECTION_ID, girders)],
        style: CIVILIAN_STYLE_ID,
    }
}

/// The back half of a [`convoy_transport`] that broke in two. The hold is open
/// to both sides and the keel is shot through, two dead drives are left of
/// four, and girders stand out of the break. No computer.
pub(super) fn convoy_wreck_stern() -> BlockShip {
    let girders = vec![
        // The open hold, between cells that are left.
        IVec3::new(-1, 0, 2),
        // Out of the break.
        IVec3::new(1, 0, 0),
        IVec3::new(1, 0, -1),
        IVec3::new(0, 1, 1),
        IVec3::new(0, 1, 0),
        IVec3::new(0, 1, -1),
        IVec3::new(0, 1, -2),
        IVec3::new(-1, -1, 0),
        IVec3::new(-1, -1, -1),
        IVec3::new(1, -1, 3),
        IVec3::new(-1, 1, 5),
    ];
    let stern = transport_cells()
        .into_iter()
        .filter(|cell| cell.z > 0)
        .collect();
    BlockShip {
        cells: carve(
            union(vec![stern, vec![IVec3::new(0, 0, 0)], girders.clone()]),
            &[
                IVec3::new(-1, 1, 1),
                IVec3::new(-1, 1, 2),
                IVec3::new(-1, 1, 3),
                IVec3::new(1, 1, 1),
                IVec3::new(1, 1, 2),
                IVec3::new(0, -1, 1),
                IVec3::new(1, -1, 1),
                IVec3::new(1, -1, 2),
            ],
        ),
        specials: vec![
            cell_part(
                DRIVE_STARBOARD_DORSAL_SECTION_ID,
                BASIC_THRUSTER_SECTION_ID,
                IVec3::new(1, 1, 5),
            ),
            cell_part(
                DRIVE_PORT_VENTRAL_SECTION_ID,
                BASIC_THRUSTER_SECTION_ID,
                IVec3::new(-1, -1, 5),
            ),
        ],
        plate: LIGHT_HULL_SECTION_ID,
        zones: vec![(TRUSS_HULL_SECTION_ID, girders)],
        style: CIVILIAN_STYLE_ID,
    }
}

/// The wreck of a bulk hauler, an open-bed freighter with the plate and the
/// hatch of a [`convoy_transport`]: a tall bow block with the cab on its roof,
/// a one-cell spine between two truss rails, and a three-deck engine block with
/// a tank pod on its starboard flank.
///
/// Scrappers took most of it: part of the freight, a length of the starboard
/// rail, corners of the bow and of the engine block, and all but two of its
/// drives.
///
/// Nothing on the port flank stands farther out than the collar, so the hull of
/// a visitor lies along it without contact.
pub(super) fn bulk_hauler_wreck() -> BlockShip {
    let girders = union(vec![
        block(IVec3::new(-1, 0, -2), IVec3::new(1, 1, 5)),
        // The starboard rail, broken amidships.
        vec![
            IVec3::new(1, 0, -2),
            IVec3::new(1, 0, -1),
            IVec3::new(1, 0, 2),
        ],
        // The mounts of two lost drives.
        vec![IVec3::new(0, 0, 5), IVec3::new(1, -1, 5)],
    ]);
    let freight = vec![
        IVec3::new(-1, 1, -2),
        IVec3::new(0, 1, -2),
        IVec3::new(1, 1, -2),
        IVec3::new(0, 1, -1),
        IVec3::new(0, 1, 1),
    ];
    let tanks = block(IVec3::new(2, 0, 3), IVec3::new(1, 1, 2));
    BlockShip {
        cells: carve(
            union(vec![
                // The bow block, the cab deck, the chin and a torn nose.
                block(IVec3::new(-1, 0, -7), IVec3::new(3, 2, 5)),
                block(IVec3::new(-1, 2, -5), IVec3::new(3, 1, 2)),
                block(IVec3::new(0, -1, -6), IVec3::new(1, 1, 3)),
                vec![IVec3::new(-1, 0, -8), IVec3::new(0, 0, -8)],
                // The spine, then the engine block.
                block(IVec3::new(0, 0, -2), IVec3::new(1, 1, 5)),
                block(IVec3::new(-1, -1, 3), IVec3::new(3, 3, 2)),
                girders.clone(),
                freight.clone(),
                tanks.clone(),
            ]),
            &[
                IVec3::new(1, 1, -7),
                IVec3::new(1, 1, -6),
                IVec3::new(1, 2, -4),
                IVec3::new(-1, 1, 3),
                IVec3::new(1, -1, 3),
            ],
        ),
        specials: vec![
            cell_part(
                BLOCK_BRIDGE_SECTION_ID,
                BASIC_CONTROLLER_SECTION_ID,
                IVec3::new(0, 2, -5),
            ),
            cell_part(
                CONTROL_AFT_SECTION_ID,
                BASIC_CONTROLLER_SECTION_ID,
                IVec3::new(0, 0, 3),
            ),
            flank_collar(
                BLOCK_PORT_COLLAR_SECTION_ID,
                FlankType::Port,
                IVec3::new(-2, 0, -4),
            ),
            cell_part(
                DRIVE_PORT_VENTRAL_SECTION_ID,
                BASIC_THRUSTER_SECTION_ID,
                IVec3::new(-1, -1, 5),
            ),
            cell_part(
                DRIVE_STARBOARD_DORSAL_SECTION_ID,
                BASIC_THRUSTER_SECTION_ID,
                IVec3::new(1, 1, 5),
            ),
        ],
        plate: LIGHT_HULL_SECTION_ID,
        zones: vec![
            (TRUSS_HULL_SECTION_ID, girders),
            (CARGO_HULL_SECTION_ID, freight),
            (TANK_HULL_SECTION_ID, tanks),
        ],
        style: SALVAGE_STYLE_ID,
    }
}

/// The cells forward of the derelict's tear: a flat spine, a stack amidships,
/// a cab, and a pod on the starboard flank.
fn derelict_bow() -> Vec<IVec3> {
    union(vec![
        block(IVec3::new(-1, 0, -3), IVec3::new(3, 1, 6)),
        block(IVec3::new(-1, 1, -2), IVec3::new(3, 1, 4)),
        vec![IVec3::new(0, 1, -3)],
        block(IVec3::new(2, 0, 0), IVec3::new(1, 1, 2)),
    ])
}

/// The derelict's freight cubes and tanks: the yard fit of a freighter past
/// ring 0, where the stack and the pod are built from parts above
/// advancement 0.
fn derelict_zones() -> Vec<(&'static str, Vec<IVec3>)> {
    vec![
        (
            CARGO_HULL_SECTION_ID,
            block(IVec3::new(-1, 1, -2), IVec3::new(3, 1, 4)),
        ),
        (
            TANK_HULL_SECTION_ID,
            block(IVec3::new(2, 0, 0), IVec3::new(1, 1, 3)),
        ),
    ]
}

/// The derelict's specials: the cab, the second computer and the collar.
fn derelict_fittings() -> Vec<Special> {
    vec![
        cell_part(
            BLOCK_BRIDGE_SECTION_ID,
            BASIC_CONTROLLER_SECTION_ID,
            IVec3::new(0, 1, -3),
        ),
        cell_part(
            CONTROL_AFT_SECTION_ID,
            BASIC_CONTROLLER_SECTION_ID,
            IVec3::new(0, 0, 1),
        ),
        flank_collar(
            BLOCK_PORT_COLLAR_SECTION_ID,
            FlankType::Port,
            IVec3::new(-2, 0, -2),
        ),
    ]
}

/// A yard-fitted freighter after a raid took its stern: reinforced plate,
/// freight cubes, a tank pod and a solar wing either side of the stack, with
/// no drive, no transom, the aft tank cube and the starboard wing's outer
/// panel gone. An older pattern than [`light_freighter`]: a flat spine with
/// the stack on it and the pod on the starboard flank.
pub(super) fn freighter_derelict() -> BlockShip {
    let mut specials = derelict_fittings();
    specials.extend([
        // Aft of the collar: beside it, the clad tip of the wing meets the
        // hull of a visitor before the two ports are close enough to dock.
        solar("solar_port_inner", IVec3::new(-2, 1, 1)),
        solar("solar_port_outer", IVec3::new(-3, 1, 1)),
        solar("solar_starboard_inner", IVec3::new(2, 1, -1)),
    ]);
    BlockShip {
        cells: carve(
            union(vec![
                derelict_bow(),
                // A ragged tear, a column at a time: the derived skin needs an
                // uneven edge to clad a break.
                vec![IVec3::new(-1, 0, 3), IVec3::new(-1, -1, 3)],
            ]),
            &[IVec3::new(1, 1, 1), IVec3::new(1, 0, 2)],
        ),
        specials,
        plate: REINFORCED_HULL_SECTION_ID,
        zones: derelict_zones(),
        style: CIVILIAN_STYLE_ID,
    }
}

/// The bounty hunter start, an arrowhead: one low deck of light plate that
/// steps out from a one-cell tip to seven cells across the wing tips, a
/// point-defense mount on each tip, and a dorsal block of the bridge, the
/// cargo intake, one plate and `drive_centre`. Five bell drives: one on each
/// wing tip, one on each of the two stern tails and the raised one over the
/// gap between them, a deck up. It out-accelerates every other armed start.
///
/// The raised bell lifts the thrust line to the height the intake lifts the
/// centre of mass to. The intake stands a cell forward of the wing tips: it
/// is the heaviest part, and the nose tip's distance from the centre of mass
/// is what limits the turn. The dorsal plate behind it carries the bell out
/// over the gap between the tails: a bell hung on the intake itself would
/// fire along the deck, and a plate beside a bell's lane puts cladding
/// across it. The collar stands on the port wing tip: a hatch inboard of the
/// tip would put the wing between it and the berth. The mounts stand on the
/// tips, clear of the intake, which is taller than they are.
pub(super) fn interceptor() -> BlockShip {
    BlockShip {
        cells: union(vec![
            // The keel from the tip to the last wing row, the dorsal plate
            // the raised bell hangs on, the two columns beside the keel,
            // which run a cell further aft as the tails, then the wing roots
            // and the tips.
            block(IVec3::new(0, 0, -4), IVec3::new(1, 1, 6)),
            vec![IVec3::new(0, 1, 1)],
            block(IVec3::new(-1, 0, -3), IVec3::new(1, 1, 6)),
            block(IVec3::new(1, 0, -3), IVec3::new(1, 1, 6)),
            block(IVec3::new(-2, 0, -1), IVec3::new(1, 1, 3)),
            block(IVec3::new(2, 0, -1), IVec3::new(1, 1, 3)),
            vec![IVec3::new(-3, 0, 1)],
            block(IVec3::new(3, 0, 0), IVec3::new(1, 1, 2)),
            vec![IVec3::new(0, 1, -2)],
        ]),
        specials: vec![
            cell_part(
                BLOCK_BRIDGE_SECTION_ID,
                BASIC_CONTROLLER_SECTION_ID,
                IVec3::new(0, 1, -2),
            ),
            turret("pdc_port", IVec3::new(-3, 1, 1)),
            turret("pdc_starboard", IVec3::new(3, 1, 1)),
            door_up_intake("cargo_intake", Vec3::new(0.0, 1.0, -0.5)),
            cell_part(
                DRIVE_PORT_SECTION_ID,
                BASIC_THRUSTER_SECTION_ID,
                IVec3::new(-1, 0, 3),
            ),
            cell_part(
                DRIVE_CENTRE_SECTION_ID,
                BASIC_THRUSTER_SECTION_ID,
                IVec3::new(0, 1, 2),
            ),
            cell_part(
                DRIVE_STARBOARD_SECTION_ID,
                BASIC_THRUSTER_SECTION_ID,
                IVec3::new(1, 0, 3),
            ),
            cell_part(
                "drive_wing_port",
                BASIC_THRUSTER_SECTION_ID,
                IVec3::new(-3, 0, 2),
            ),
            cell_part(
                "drive_wing_starboard",
                BASIC_THRUSTER_SECTION_ID,
                IVec3::new(3, 0, 2),
            ),
            flank_collar(
                BLOCK_PORT_COLLAR_SECTION_ID,
                FlankType::Port,
                IVec3::new(-3, 0, 0),
            ),
        ],
        plate: LIGHT_HULL_SECTION_ID,
        zones: vec![],
        style: ARMOURED_STYLE_ID,
    }
}

/// The pirate start, a hammerhead: a five-wide head behind a stepped nose,
/// with a raised end on each side carrying a point-defense mount and the
/// cargo intake between them and a brow cell ahead of it, then a spine one
/// cell wide and two decks high to a stern with a two-deck drive stack on its
/// port side and one bell on an outrigger pod off the starboard quarter. Its
/// lopsided stern reads as a refit, not a yard design.
///
/// The spine is two decks so that no one cell carries the stern: the lower
/// deck runs aft from the bridge and the upper one from the intake, and the
/// stack joins both. `drive_centre` stands on the upper deck, so the cell
/// the pod's strut hangs from carries no bell of its own.
///
/// The stack's two bells one cell to port and the spine's own bell, against
/// the pod's one two cells to starboard, put the thrust line on the
/// centreline, where the stack and the collar hold the centre of mass against
/// the pod.
pub(super) fn raider() -> BlockShip {
    BlockShip {
        cells: union(vec![
            // The nose and its step, the head, then the raised ends the
            // mounts stand on and the brow between them.
            vec![IVec3::new(0, 0, -5)],
            block(IVec3::new(-1, 0, -4), IVec3::new(3, 1, 1)),
            block(IVec3::new(-2, 0, -3), IVec3::new(5, 1, 2)),
            block(IVec3::new(-2, 1, -3), IVec3::new(1, 1, 2)),
            block(IVec3::new(2, 1, -3), IVec3::new(1, 1, 2)),
            vec![IVec3::new(0, 1, -4)],
            // The spine, then the drive stack on its port side.
            block(IVec3::new(0, 0, -1), IVec3::new(1, 2, 3)),
            block(IVec3::new(-1, 0, 1), IVec3::new(1, 2, 1)),
            // The strut joins the pod's aft cell, so the pod's forward cell
            // stands clear of the spine.
            vec![IVec3::new(1, 0, 1)],
            block(IVec3::new(2, 0, 0), IVec3::new(1, 1, 2)),
        ]),
        specials: vec![
            cell_part(
                BLOCK_BRIDGE_SECTION_ID,
                BASIC_CONTROLLER_SECTION_ID,
                IVec3::new(0, 0, -2),
            ),
            turret("pdc_port", IVec3::new(-2, 2, -3)),
            turret("pdc_starboard", IVec3::new(2, 2, -3)),
            door_up_intake("cargo_intake", Vec3::new(0.0, 1.0, -2.5)),
            cell_part(
                DRIVE_PORT_SECTION_ID,
                BASIC_THRUSTER_SECTION_ID,
                IVec3::new(-1, 0, 2),
            ),
            cell_part(
                DRIVE_PORT_DORSAL_SECTION_ID,
                BASIC_THRUSTER_SECTION_ID,
                IVec3::new(-1, 1, 2),
            ),
            cell_part(
                DRIVE_CENTRE_SECTION_ID,
                BASIC_THRUSTER_SECTION_ID,
                IVec3::new(0, 1, 2),
            ),
            cell_part(
                "drive_outrigger",
                BASIC_THRUSTER_SECTION_ID,
                IVec3::new(2, 0, 2),
            ),
            flank_collar(
                BLOCK_PORT_COLLAR_SECTION_ID,
                FlankType::Port,
                IVec3::new(-3, 0, -3),
            ),
        ],
        plate: LIGHT_HULL_SECTION_ID,
        zones: vec![],
        style: SCRAP_STYLE_ID,
    }
}

/// The military start: a plan of light plate that widens in two steps, from
/// a one-cell nose to three-cell shoulders to a docking collar and a strake
/// of two cells on each flank. One point-defense mount on the nose face,
/// where the hull cannot mask its forward arc, a torpedo bay under the nose,
/// the cargo intake on the fore deck, and a tower aft with the second mount
/// on its roof. Three bell drives in a triangle: one on each of the two
/// stern tails and `drive_centre` behind the tower, a deck above the gap
/// between them. It stays the armed start with the least hull to lose.
///
/// The bridge is the deck cell the tower stands on, not a tower cell: a
/// tower cell reaches the hull through the one cell below it, so a bridge up
/// there would be one plate from losing the whole ship.
pub(super) fn patrol_picket() -> BlockShip {
    BlockShip {
        cells: union(vec![
            block(IVec3::new(0, 0, -4), IVec3::new(1, 1, 6)),
            block(IVec3::new(-1, 0, -3), IVec3::new(1, 1, 6)),
            block(IVec3::new(1, 0, -3), IVec3::new(1, 1, 6)),
            block(IVec3::new(-2, 0, 0), IVec3::new(1, 1, 2)),
            block(IVec3::new(2, 0, 0), IVec3::new(1, 1, 2)),
            // The tower, a clear cell aft of the intake so no plate stands
            // beside the door's lane.
            block(IVec3::new(0, 1, 1), IVec3::new(1, 2, 1)),
        ]),
        specials: vec![
            cell_part(
                BLOCK_BRIDGE_SECTION_ID,
                BASIC_CONTROLLER_SECTION_ID,
                IVec3::new(0, 0, 1),
            ),
            // Rotate the mount's -Y base onto the nose's -Z face. The
            // half-cell mount then centres just outside it.
            part(
                PICKET_GUN_SECTION_ID,
                PDC_KINETIC_TURRET_SECTION_ID,
                Vec3::new(0.0, 0.0, -4.75),
                Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2),
            ),
            turret("pdc_dorsal", IVec3::new(0, 3, 1)),
            // Hung under the nose by its top sockets: a bay beside the nose
            // would mask the nose mount's arc on that flank.
            part(
                "torpedo_keel",
                TORPEDO_SECTION_ID,
                Vec3::new(0.0, -1.0, -3.5),
                Quat::IDENTITY,
            ),
            door_up_intake("cargo_intake", Vec3::new(0.0, 1.0, -1.5)),
            cell_part(
                DRIVE_PORT_SECTION_ID,
                BASIC_THRUSTER_SECTION_ID,
                IVec3::new(-1, 0, 3),
            ),
            cell_part(
                DRIVE_CENTRE_SECTION_ID,
                BASIC_THRUSTER_SECTION_ID,
                IVec3::new(0, 1, 2),
            ),
            cell_part(
                DRIVE_STARBOARD_SECTION_ID,
                BASIC_THRUSTER_SECTION_ID,
                IVec3::new(1, 0, 3),
            ),
            flank_collar(
                BLOCK_PORT_COLLAR_SECTION_ID,
                FlankType::Port,
                IVec3::new(-2, 0, -1),
            ),
            flank_collar(
                BLOCK_STARBOARD_COLLAR_SECTION_ID,
                FlankType::Starboard,
                IVec3::new(2, 0, -1),
            ),
        ],
        plate: LIGHT_HULL_SECTION_ID,
        zones: vec![],
        style: PATROL_STYLE_ID,
    }
}

/// The tutorial range's hull, flown by the trainer and the drones: a slim
/// dart of light plate with one point-defense mount on the nose face, where
/// the hull cannot mask its forward arc, and a dorsal spine over two bell
/// drives. Scenario-only, so it carries no cargo intake.
pub(super) fn training_picket() -> BlockShip {
    BlockShip {
        cells: union(vec![
            block(IVec3::new(-1, 0, -2), IVec3::new(3, 1, 5)),
            block(IVec3::new(0, 1, -1), IVec3::new(1, 1, 3)),
            vec![IVec3::new(0, 0, -3)],
        ]),
        specials: vec![
            cell_part(
                BLOCK_BRIDGE_SECTION_ID,
                BASIC_CONTROLLER_SECTION_ID,
                IVec3::new(0, 1, -1),
            ),
            // Rotate the mount's -Y base onto the nose's -Z face. The
            // half-cell mount then centres just outside it.
            part(
                PICKET_GUN_SECTION_ID,
                PDC_KINETIC_TURRET_SECTION_ID,
                Vec3::new(0.0, 0.0, -3.75),
                Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2),
            ),
            cell_part(
                DRIVE_PORT_SECTION_ID,
                BASIC_THRUSTER_SECTION_ID,
                IVec3::new(-1, 0, 2),
            ),
            cell_part(
                DRIVE_STARBOARD_SECTION_ID,
                BASIC_THRUSTER_SECTION_ID,
                IVec3::new(1, 0, 2),
            ),
            flank_collar(
                BLOCK_PORT_COLLAR_SECTION_ID,
                FlankType::Port,
                IVec3::new(-2, 0, 0),
            ),
        ],
        plate: LIGHT_HULL_SECTION_ID,
        zones: vec![],
        style: ARMOURED_STYLE_ID,
    }
}

/// The Line Warship class, the military goal: a long armoured body over a
/// keel, two shoulders carrying a torpedo bay forward and a bell drive aft,
/// a railgun on the bow, six point-defense mounts over both hemispheres, a
/// dorsal bridge tower, a cargo intake on the aft deck, a docking collar off
/// each shoulder and one vectoring drive on the transom.
pub(super) fn line_warship() -> BlockShip {
    BlockShip {
        cells: union(vec![
            block(IVec3::new(-1, 0, -6), IVec3::new(3, 2, 14)),
            // A narrow nose for the lance: a full-width bow would clad the
            // torpedo bays' lanes shut.
            block(IVec3::new(0, 0, -7), IVec3::new(1, 2, 1)),
            // The keel squares the transom off to the drive's 3x3 face and
            // gives the ventral mounts a plate to hang from.
            block(IVec3::new(-1, -1, -1), IVec3::new(3, 1, 9)),
            block(IVec3::new(-2, 0, -4), IVec3::new(1, 1, 12)),
            block(IVec3::new(2, 0, -4), IVec3::new(1, 1, 12)),
            block(IVec3::new(0, 2, -3), IVec3::new(1, 1, 3)),
        ]),
        specials: vec![
            cell_part(
                BLOCK_BRIDGE_SECTION_ID,
                BASIC_CONTROLLER_SECTION_ID,
                IVec3::new(0, 2, -2),
            ),
            cell_part(
                "control_fore",
                BASIC_CONTROLLER_SECTION_ID,
                IVec3::new(0, 0, -5),
            ),
            cell_part(
                "control_mid",
                BASIC_CONTROLLER_SECTION_ID,
                IVec3::new(0, 0, 0),
            ),
            cell_part(
                CONTROL_AFT_SECTION_ID,
                BASIC_CONTROLLER_SECTION_ID,
                IVec3::new(0, 0, 5),
            ),
            part(
                MAIN_DRIVE_SECTION_ID,
                VECTOR_THRUSTER_SECTION_ID,
                Vec3::new(0.0, 0.0, 8.5),
                Quat::IDENTITY,
            ),
            cell_part(
                DRIVE_PORT_SECTION_ID,
                BASIC_THRUSTER_SECTION_ID,
                IVec3::new(-2, 0, 7),
            ),
            cell_part(
                DRIVE_STARBOARD_SECTION_ID,
                BASIC_THRUSTER_SECTION_ID,
                IVec3::new(2, 0, 7),
            ),
            part(
                "railgun_spinal",
                RAILGUN_LANCE_SECTION_ID,
                Vec3::new(0.0, 0.0, -9.0),
                Quat::IDENTITY,
            ),
            part(
                "torpedo_port",
                TORPEDO_SECTION_ID,
                Vec3::new(-2.0, 0.0, -5.5),
                Quat::IDENTITY,
            ),
            part(
                "torpedo_starboard",
                TORPEDO_SECTION_ID,
                Vec3::new(2.0, 0.0, -5.5),
                Quat::IDENTITY,
            ),
            turret(LINE_WARSHIP_PDC_IDS[0], IVec3::new(-1, 2, -5)),
            turret(LINE_WARSHIP_PDC_IDS[1], IVec3::new(1, 2, -5)),
            turret(LINE_WARSHIP_PDC_IDS[2], IVec3::new(-1, 2, 3)),
            turret(LINE_WARSHIP_PDC_IDS[3], IVec3::new(1, 2, 3)),
            under_turret(LINE_WARSHIP_PDC_IDS[4], IVec3::new(-1, -2, 2)),
            under_turret(LINE_WARSHIP_PDC_IDS[5], IVec3::new(1, -2, 2)),
            flank_collar(
                BLOCK_PORT_COLLAR_SECTION_ID,
                FlankType::Port,
                IVec3::new(-3, 0, 0),
            ),
            flank_collar(
                BLOCK_STARBOARD_COLLAR_SECTION_ID,
                FlankType::Starboard,
                IVec3::new(3, 0, 0),
            ),
            door_up_intake("cargo_intake", Vec3::new(0.0, 2.0, 5.5)),
        ],
        plate: REINFORCED_HULL_SECTION_ID,
        zones: vec![],
        style: ARMOURED_STYLE_ID,
    }
}

/// Loose plating: the small piece a debris field is mostly built from.
pub(super) fn debris_plate() -> BlockShip {
    wreck(union(vec![
        block(IVec3::new(-1, 0, -1), IVec3::new(3, 1, 3)),
        vec![IVec3::new(2, 0, 0), IVec3::new(0, 1, 1)],
    ]))
}

/// A piece of a transport's frame: bare girders with a few plates left on them.
pub(super) fn debris_frame() -> BlockShip {
    let girders = vec![
        IVec3::new(-1, 0, 1),
        IVec3::new(-1, 0, 2),
        IVec3::new(0, 0, 1),
        IVec3::new(1, 0, -1),
        IVec3::new(1, 0, -2),
        IVec3::new(1, 1, 1),
        IVec3::new(1, 1, 2),
        IVec3::new(1, 1, 3),
    ];
    BlockShip {
        cells: union(vec![
            block(IVec3::new(-1, 0, 0), IVec3::new(3, 1, 1)),
            vec![IVec3::new(1, 1, 0)],
            girders.clone(),
        ]),
        specials: vec![],
        plate: LIGHT_HULL_SECTION_ID,
        zones: vec![(TRUSS_HULL_SECTION_ID, girders)],
        style: CIVILIAN_STYLE_ID,
    }
}

/// A corner that broke out of a transport's hold, with its torn girders.
pub(super) fn debris_hold() -> BlockShip {
    let girders = vec![
        IVec3::new(0, 0, 2),
        IVec3::new(0, 0, 3),
        IVec3::new(-1, 1, 1),
        IVec3::new(-1, 1, 2),
        IVec3::new(0, 0, -2),
    ];
    BlockShip {
        cells: union(vec![
            block(IVec3::new(-1, 0, -1), IVec3::new(2, 1, 3)),
            vec![
                IVec3::new(-1, 1, -1),
                IVec3::new(-1, 1, 0),
                IVec3::new(1, 0, 0),
            ],
            girders.clone(),
        ]),
        specials: vec![],
        plate: LIGHT_HULL_SECTION_ID,
        zones: vec![(TRUSS_HULL_SECTION_ID, girders)],
        style: CIVILIAN_STYLE_ID,
    }
}

/// The waystation: a two-deck plated block with the bridge set into the top
/// deck, a second flight computer in the far corner of the lower deck and a
/// docking collar standing off the port flank. No drive: a station is
/// parked, and its computers only hold the attitude it was placed at.
pub(super) fn waystation() -> BlockShip {
    BlockShip {
        cells: block(IVec3::new(-1, 0, -1), IVec3::new(3, 2, 3)),
        specials: vec![
            cell_part(
                BLOCK_BRIDGE_SECTION_ID,
                BASIC_CONTROLLER_SECTION_ID,
                IVec3::new(0, 1, 0),
            ),
            cell_part(
                WAYSTATION_LOWER_BRIDGE_SECTION_ID,
                BASIC_CONTROLLER_SECTION_ID,
                IVec3::new(1, 0, 1),
            ),
            flank_collar(
                BLOCK_PORT_COLLAR_SECTION_ID,
                FlankType::Port,
                IVec3::new(-2, 0, 0),
            ),
        ],
        plate: REINFORCED_HULL_SECTION_ID,
        zones: vec![],
        style: INDUSTRIAL_STYLE_ID,
    }
}

/// One debris piece: industrial plating with no computer, drive or gun, so it
/// never reports itself neutralized.
fn wreck(cells: Vec<IVec3>) -> BlockShip {
    BlockShip {
        cells,
        specials: vec![],
        plate: REINFORCED_HULL_SECTION_ID,
        zones: vec![],
        style: INDUSTRIAL_STYLE_ID,
    }
}

/// A special placed at an arbitrary pose: a drive standing off a transom, a
/// gun seated on a nose face, a bay sunk into a flank.
pub(super) fn part(id: &str, prototype: &'static str, position: Vec3, rotation: Quat) -> Special {
    Special {
        id: id.to_string(),
        prototype,
        position,
        rotation,
    }
}

/// A turret standing in `cell`, seated down onto the top face of the hull cell
/// below it. The mount's socket is a quarter cell off its centre, so the
/// turret sits that far into its own cell rather than floating in the middle
/// of it.
fn turret(id: &'static str, cell: IVec3) -> Special {
    Special {
        id: id.to_string(),
        prototype: PDC_KINETIC_TURRET_SECTION_ID,
        position: cell.as_vec3() + TURRET_SEAT,
        rotation: Quat::IDENTITY,
    }
}

/// The same turret hung under a hull cell, rolled over so its socket still
/// faces the plate it stands on.
fn under_turret(id: &'static str, cell: IVec3) -> Special {
    Special {
        id: id.to_string(),
        prototype: PDC_KINETIC_TURRET_SECTION_ID,
        position: cell.as_vec3() - TURRET_SEAT,
        rotation: Quat::from_rotation_z(std::f32::consts::PI),
    }
}

/// A docking collar on a hull's `flank`, hatch outboard.
///
/// The port's one blind face is its own `-Z`, so a quarter turn about Y puts
/// the hatch on the flank's side and leaves the `+Z` socket facing the plate
/// inboard of it. `cell` is the collar's own cell, one step outboard of the
/// hull cell it mates to: a collar sunk into the skin would be a hatch that
/// opens into structure.
fn flank_collar(id: &'static str, flank: FlankType, cell: IVec3) -> Special {
    let turn = match flank {
        FlankType::Port => std::f32::consts::FRAC_PI_2,
        FlankType::Starboard => -std::f32::consts::FRAC_PI_2,
    };
    Special {
        id: id.to_string(),
        prototype: DOCKING_PORT_SECTION_ID,
        position: cell.as_vec3(),
        rotation: Quat::from_rotation_y(turn),
    }
}

/// A special that occupies one whole cell, replacing the plate that would
/// otherwise be there.
fn cell_part(id: &'static str, prototype: &'static str, cell: IVec3) -> Special {
    Special {
        id: id.to_string(),
        prototype,
        position: cell.as_vec3(),
        rotation: Quat::IDENTITY,
    }
}

/// A cargo intake lying on a deck with its door up: local -Z (the door) turns
/// to world +Y and local +Y to world +Z, so it covers three cells across and
/// two along at `centre`'s height. It is off-grid, so its cells are not hull.
fn door_up_intake(id: &'static str, centre: Vec3) -> Special {
    part(
        id,
        CARGO_INTAKE_SECTION_ID,
        centre,
        Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
    )
}

/// One solar panel standing in `cell`. It mates only side to side, so a
/// wing is a row of panels off a hull flank.
fn solar(id: &'static str, cell: IVec3) -> Special {
    cell_part(id, SOLAR_PANEL_SECTION_ID, cell)
}

impl BlockShip {
    /// The same hull with a plate in the place of each drive.
    pub(super) fn without_drives(mut self) -> Self {
        self.specials.retain(|part| {
            ![DRIVE_PORT_SECTION_ID, DRIVE_STARBOARD_SECTION_ID].contains(&part.id.as_str())
        });
        self
    }

    /// The section list a catalog entry is built from: one plate per cell no
    /// special claimed, built from its zone's prototype or the hull plate,
    /// then the specials themselves.
    pub(super) fn sections(self) -> Vec<SpaceshipSectionConfig> {
        let plate = self.plate;
        let zoned: HashMap<IVec3, &'static str> = self
            .zones
            .iter()
            .flat_map(|(prototype, cells)| cells.iter().map(move |cell| (*cell, *prototype)))
            .collect();
        let claimed: HashSet<IVec3> = self
            .specials
            .iter()
            .filter_map(|part| {
                let rounded = part.position.round();
                part.position
                    .abs_diff_eq(rounded, 1e-5)
                    .then_some(rounded.as_ivec3())
            })
            .collect();

        let mut sections: Vec<_> = self
            .cells
            .into_iter()
            .filter(|cell| !claimed.contains(cell))
            .enumerate()
            .map(|(index, cell)| SpaceshipSectionConfig {
                id: format!("plate_{index}"),
                position: cell.as_vec3(),
                rotation: Quat::IDENTITY,
                source: SectionSource::prototype(zoned.get(&cell).copied().unwrap_or(plate)),
            })
            .collect();
        sections.extend(self.specials.iter().map(|part| SpaceshipSectionConfig {
            id: part.id.clone(),
            position: part.position,
            rotation: part.rotation,
            source: SectionSource::prototype(part.prototype),
        }));
        sections
    }
}

/// A solid box of cells: `size` cells from `origin`, inclusive of the origin.
fn block(origin: IVec3, size: IVec3) -> Vec<IVec3> {
    (0..size.x)
        .flat_map(|x| {
            (0..size.y).flat_map(move |y| (0..size.z).map(move |z| origin + IVec3::new(x, y, z)))
        })
        .collect()
}

/// `cells` without the `hole`: the cells a ruin tore away.
fn carve(cells: Vec<IVec3>, hole: &[IVec3]) -> Vec<IVec3> {
    cells
        .into_iter()
        .filter(|cell| !hole.contains(cell))
        .collect()
}

/// Every cell of every part, each one once and in first-seen order, so a hull
/// built from overlapping boxes stays a stable section list.
fn union(parts: Vec<Vec<IVec3>>) -> Vec<IVec3> {
    let mut seen = HashSet::new();
    parts
        .into_iter()
        .flatten()
        .filter(|cell| seen.insert(*cell))
        .collect()
}
