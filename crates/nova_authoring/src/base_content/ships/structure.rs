//! The base game's large derelict structures: a dead solar array and a broken
//! station frame, to fly through and around.
//!
//! Each is a ship design like the wrecks in [`super::block`], with no computer,
//! drive or gun. A line of structure is written as a map, one letter per cell
//! ([`Structure::girders`], [`Structure::panels`]), because most cells hold a
//! part with a direction. Cells are BUILD-GRID cells of 10 m.

use std::f32::consts::{FRAC_PI_2, PI};

use bevy::prelude::*;

use super::block::{part, BlockShip, Special};
use crate::base_content::{
    sections::{
        BENT_TRUSS_SECTION_ID, CUT_SOLAR_PANEL_SECTION_ID, CUT_TRUSS_SECTION_ID,
        LIGHT_HULL_SECTION_ID, SOLAR_PANEL_SECTION_ID, TORN_SOLAR_PANEL_SECTION_ID,
        TRUSS_HULL_SECTION_ID,
    },
    styles::SALVAGE_STYLE_ID,
};

/// The axis a line of girders runs along, toward its positive end.
#[derive(Clone, Copy)]
enum AxisType {
    X,
    Y,
    Z,
}

impl AxisType {
    fn step(self) -> IVec3 {
        match self {
            Self::X => IVec3::X,
            Self::Y => IVec3::Y,
            Self::Z => IVec3::Z,
        }
    }

    /// The turn that takes a girder's own `+Z` onto this axis.
    fn forward(self) -> Quat {
        match self {
            Self::X => Quat::from_rotation_y(FRAC_PI_2),
            Self::Y => Quat::from_rotation_x(-FRAC_PI_2),
            Self::Z => Quat::IDENTITY,
        }
    }

    /// The turn that takes a girder's own `+Z` onto the opposite direction.
    fn backward(self) -> Quat {
        match self {
            Self::X => Quat::from_rotation_y(-FRAC_PI_2),
            Self::Y => Quat::from_rotation_x(FRAC_PI_2),
            Self::Z => Quat::from_rotation_y(PI),
        }
    }
}

/// A structure under construction: its hull cubes and its directed parts.
#[derive(Default)]
struct Structure {
    cubes: Vec<IVec3>,
    parts: Vec<Special>,
}

impl Structure {
    fn add(&mut self, name: &str, prototype: &'static str, cell: IVec3, rotation: Quat) {
        let id = format!("{name}_{}", self.parts.len());
        self.parts
            .push(part(&id, prototype, cell.as_vec3(), rotation));
    }

    /// A line of girders from `first` along `axis`, one letter per cell:
    /// `C` a hull cube, `t` a truss, `b` a bent truss, `.` nothing. A cut end
    /// points the way its girders stick out: `>` along the axis, `<` against
    /// it.
    ///
    /// # Panics
    /// `map` holds another letter.
    fn girders(&mut self, map: &str, first: IVec3, axis: AxisType) {
        for (index, letter) in (0..).zip(map.chars()) {
            let cell = first + axis.step() * index;
            match letter {
                'C' => self.cubes.push(cell),
                't' => self.add("truss", TRUSS_HULL_SECTION_ID, cell, axis.forward()),
                'b' => self.add("bent", BENT_TRUSS_SECTION_ID, cell, axis.forward()),
                '<' => self.add("cut", CUT_TRUSS_SECTION_ID, cell, axis.forward()),
                '>' => self.add("cut", CUT_TRUSS_SECTION_ID, cell, axis.backward()),
                '.' => {}
                other => panic!("'{other}' is not a girder in '{map}'"),
            }
        }
    }

    /// A row of solar panels off the mast cell `(0, 0, z)`, read outward to
    /// `+X`, or to `-X` if `port`: `P` a panel, `T` a torn one, `S` the broken
    /// end of the row.
    ///
    /// # Panics
    /// `map` holds another letter.
    fn panels(&mut self, map: &str, z: i32, port: bool) {
        let (side, rotation) = if port {
            (-1, Quat::from_rotation_y(PI))
        } else {
            (1, Quat::IDENTITY)
        };
        for (out, letter) in (1..).zip(map.chars()) {
            let cell = IVec3::new(side * out, 0, z);
            match letter {
                'P' => self.add("panel", SOLAR_PANEL_SECTION_ID, cell, rotation),
                'T' => self.add("torn", TORN_SOLAR_PANEL_SECTION_ID, cell, rotation),
                'S' => self.add("end", CUT_SOLAR_PANEL_SECTION_ID, cell, rotation),
                other => panic!("'{other}' is not a panel in '{map}'"),
            }
        }
    }

    fn design(self) -> BlockShip {
        BlockShip {
            cells: self.cubes,
            specials: self.parts,
            plate: LIGHT_HULL_SECTION_ID,
            zones: vec![],
            style: SALVAGE_STYLE_ID,
        }
    }
}

/// The dead solar array: a mast along Z with rows of panels to both sides and
/// a boom along the tips of the rows, 170 m each way and one cell thick.
///
/// Four rows are gone amidships on the starboard side. The mast, the boom and
/// the next whole rows frame that bay, and a ship can fly through it.
pub(super) fn derelict_solar_array() -> BlockShip {
    // Starboard and port, one line per pair of cubes on the mast, bow first.
    const ROWS: [[&str; 2]; 12] = [
        ["PPPTTPP", "PTS"],
        ["PTTPPPP", "PPTS"],
        ["TPPPPTP", "PPPTPPT"],
        ["PTPPPPT", "PTTPPPP"],
        ["PS", "PPPPTPP"],
        ["S", "TPPPPTT"],
        ["TS", "PPTPPPP"],
        ["PTS", "PTPTPPP"],
        ["PPPTPTP", "PPTS"],
        ["PTPPTPT", "PS"],
        ["PTPPS", "S"],
        ["TTS", ""],
    ];
    const MAST: &str = "CCtCCbCCtCCbCCtCC";
    const BOW: i32 = -8;

    let mut array = Structure::default();
    array.girders(MAST, IVec3::new(0, 0, BOW), AxisType::Z);
    let cubes = (BOW..)
        .zip(MAST.chars())
        .filter(|(_, letter)| *letter == 'C');
    for ((z, _), [starboard, port]) in cubes.zip(ROWS) {
        array.panels(starboard, z, false);
        array.panels(port, z, true);
    }
    array.girders("CCtCCtbtttttCC", IVec3::new(8, 0, BOW), AxisType::Z);
    array.girders("<CCtCCtCC>", IVec3::new(-8, 0, -6), AxisType::Z);
    array.design()
}

/// The broken station frame: three square frames, 110 m across and 90 m open
/// inside, in a row along Z with a girder at each corner. The first frame is
/// nearly whole, the last one is half gone.
pub(super) fn derelict_station_frame() -> BlockShip {
    /// How far the sides of a frame stand from its middle, in cells.
    const REACH: i32 = 5;

    let mut frame = Structure::default();
    // Each frame: its top, bottom, port and starboard side between the corners.
    for (z, [top, bottom, port, starboard]) in [
        (-6, ["tttbCtttt", "ttttCtbtt", "tt>..<Ctt", "tttbCtttt"]),
        (0, ["tt>...<tt", "ttttCtttt", "ttttCtbtt", "tb>......"]),
        (6, ["t>.......", "ttbtCtt>.", "ttb>.....", ""]),
    ] {
        let start = 1 - REACH;
        frame.girders(top, IVec3::new(start, REACH, z), AxisType::X);
        frame.girders(bottom, IVec3::new(start, -REACH, z), AxisType::X);
        frame.girders(port, IVec3::new(-REACH, start, z), AxisType::Y);
        frame.girders(starboard, IVec3::new(REACH, start, z), AxisType::Y);
    }
    // The corner girders, with the corner cubes of the frames in them.
    for (x, y, corner) in [
        (1, 1, "CttbttC>"),
        (-1, 1, "CttbttCttbttC>"),
        (1, -1, "CtttttCtb>"),
        (-1, -1, "CtttttCtttttCb>"),
    ] {
        frame.girders(corner, IVec3::new(x * REACH, y * REACH, -6), AxisType::Z);
    }
    // Hull plates that still hang on the cubes in the sides.
    frame.cubes.extend(
        [
            [0, 6, -7],
            [0, 6, -6],
            [0, 6, -5],
            [1, 6, -6],
            [4, 0, -6],
            [0, -4, -6],
            [0, -4, 0],
            [0, -4, 1],
            [1, -4, 0],
            [0, -6, -1],
            [0, -6, 0],
            [0, -6, 1],
            [-4, 0, 0],
            [-4, 0, 1],
            [-6, 0, 0],
            [-6, 1, 0],
            [-6, 1, -1],
            [0, -4, 6],
        ]
        .map(IVec3::from_array),
    );
    frame.design()
}
