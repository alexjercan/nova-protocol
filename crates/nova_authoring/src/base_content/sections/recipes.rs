//! Build recipes for the base section prototypes: the parts and credits a
//! station charges to rebuild one lost section.
//!
//! One function per recipe row, so the whole table reads in one place and an
//! inline section in a base scenario takes the row of the prototype it copies.
//! Every part is one of the eight intermediates (`super::super::items`), and a
//! section's tier reads from its parts: a second-tier section spends one
//! armor plate ([`armor_mark`]), a third-tier one composite. Prices are
//! provisional values, not a balance decision. `strip_yield` is the share of
//! each part a strip gives back: 0.5 for most sections, 0.3 for the large
//! drives, whose nozzles and frames do not survive a teardown whole. A row
//! whose every part rounds to nothing at its yield names one in `strip_keep`,
//! so a whole section gives that part back. The recipe lint holds every row
//! below its own price at strip.

use std::collections::BTreeMap;

use nova_gameplay::prelude::{BuildRecipe, CraftTierType, ItemDesignId};

use crate::base_content::items::{
    ARMOR_PLATE, CAPACITOR, CIRCUIT, COMPOSITE, FRAME, MECHANISM, NOZZLE, PANEL,
};

/// The strip share of most recipes.
const STRIP_YIELD: f32 = 0.5;
/// The strip share of the large drives.
const LARGE_DRIVE_STRIP_YIELD: f32 = 0.3;

fn recipe(credits: u32, parts: &[(&str, u32)], strip_yield: f32) -> BuildRecipe {
    BuildRecipe {
        credits,
        parts: parts
            .iter()
            .map(|&(id, count)| (ItemDesignId::from(id), count))
            .collect::<BTreeMap<_, _>>(),
        strip_yield,
        strip_keep: None,
    }
}

/// The armor plate mark of a second-tier variant: the base row plus one
/// armor plate, at half again the credits. One rule for the variants of a
/// first-tier row, so a retune of a base row moves its variant with it.
fn armor_mark(base: BuildRecipe) -> BuildRecipe {
    let mut parts = base.parts;
    *parts.entry(ItemDesignId::from(ARMOR_PLATE)).or_default() += 1;
    BuildRecipe {
        credits: base.credits * 3 / 2,
        parts,
        strip_yield: base.strip_yield,
        strip_keep: base.strip_keep,
    }
}

/// Reinforced, cargo and tank hull.
pub(crate) fn heavy_hull() -> BuildRecipe {
    recipe(
        160,
        &[(FRAME, 1), (PANEL, 2), (ARMOR_PLATE, 1)],
        STRIP_YIELD,
    )
}

/// Light hull. A whole one gives back its panel.
pub(crate) fn light_hull() -> BuildRecipe {
    BuildRecipe {
        strip_keep: Some(ItemDesignId::from(PANEL)),
        ..recipe(80, &[(FRAME, 1), (PANEL, 1)], STRIP_YIELD)
    }
}

/// Capital bulkhead: reinforced plate at half again its credits.
pub(crate) fn capital_bulkhead() -> BuildRecipe {
    recipe(
        240,
        &[(ARMOR_PLATE, 2), (FRAME, 2), (PANEL, 3)],
        STRIP_YIELD,
    )
}

/// Station truss: two frames.
pub(crate) fn truss_hull() -> BuildRecipe {
    recipe(60, &[(FRAME, 2)], STRIP_YIELD)
}

/// Station solar panel.
pub(crate) fn solar_panel() -> BuildRecipe {
    recipe(40, &[(CIRCUIT, 2), (FRAME, 1), (COMPOSITE, 1)], STRIP_YIELD)
}

/// Basic thruster. A whole one gives back its nozzle.
pub(crate) fn basic_thruster() -> BuildRecipe {
    BuildRecipe {
        strip_keep: Some(ItemDesignId::from(NOZZLE)),
        ..recipe(60, &[(NOZZLE, 1), (FRAME, 1), (PANEL, 1)], STRIP_YIELD)
    }
}

/// Vector thruster.
pub(crate) fn vector_thruster() -> BuildRecipe {
    recipe(
        400,
        &[(NOZZLE, 4), (FRAME, 2), (PANEL, 2), (ARMOR_PLATE, 1)],
        LARGE_DRIVE_STRIP_YIELD,
    )
}

/// Capital thruster.
pub(crate) fn capital_thruster() -> BuildRecipe {
    recipe(
        1200,
        &[(NOZZLE, 10), (FRAME, 6), (PANEL, 4), (COMPOSITE, 2)],
        LARGE_DRIVE_STRIP_YIELD,
    )
}

/// Basic controller.
pub(crate) fn controller() -> BuildRecipe {
    recipe(100, &[(CIRCUIT, 2), (PANEL, 1)], STRIP_YIELD)
}

/// Armoured controller.
pub(crate) fn armoured_controller() -> BuildRecipe {
    armor_mark(controller())
}

/// A PDC mount with one mechanism per muzzle and one more for the traverse,
/// kinetic or pierce alike. A mount whose `advancement` reaches the T2
/// generation floor, the pierce pair, adds the armor plate mark at the same
/// credits.
pub(crate) fn pdc_turret(muzzles: u32, advancement: f32) -> BuildRecipe {
    let mut base = recipe(
        100,
        &[(MECHANISM, muzzles + 1), (FRAME, 1), (PANEL, 1)],
        STRIP_YIELD,
    );
    if advancement >= CraftTierType::T2.floor() {
        *base
            .parts
            .entry(ItemDesignId::from(ARMOR_PLATE))
            .or_default() += 1;
    }
    base
}

/// The Serpent and the Lance bay: the tube is the same, only the load differs.
pub(crate) fn torpedo_bay() -> BuildRecipe {
    recipe(
        150,
        &[(MECHANISM, 1), (CIRCUIT, 1), (FRAME, 2), (PANEL, 2)],
        STRIP_YIELD,
    )
}

/// Dart torpedo bay.
pub(crate) fn dart_torpedo_bay() -> BuildRecipe {
    armor_mark(torpedo_bay())
}

/// Railgun lance.
pub(crate) fn railgun_lance() -> BuildRecipe {
    recipe(
        300,
        &[(CAPACITOR, 3), (FRAME, 2), (PANEL, 2), (COMPOSITE, 1)],
        STRIP_YIELD,
    )
}

/// Heavy lance: the lance with a second composite, at half again the
/// credits.
pub(crate) fn heavy_railgun() -> BuildRecipe {
    recipe(
        450,
        &[(CAPACITOR, 3), (FRAME, 2), (PANEL, 2), (COMPOSITE, 2)],
        STRIP_YIELD,
    )
}

/// Docking port.
pub(crate) fn docking_port() -> BuildRecipe {
    recipe(80, &[(MECHANISM, 2), (FRAME, 1), (PANEL, 1)], STRIP_YIELD)
}

/// Wide-gate docking port.
pub(crate) fn wide_docking_port() -> BuildRecipe {
    armor_mark(docking_port())
}

/// Cargo intake.
pub(crate) fn cargo_intake() -> BuildRecipe {
    recipe(60, &[(MECHANISM, 2), (FRAME, 1), (PANEL, 2)], STRIP_YIELD)
}

/// Wide intake.
pub(crate) fn wide_intake() -> BuildRecipe {
    armor_mark(cargo_intake())
}

/// Mining beam. A whole one gives back its capacitor, and so does the long
/// beam that marks it.
pub(crate) fn mining_beam() -> BuildRecipe {
    BuildRecipe {
        strip_keep: Some(ItemDesignId::from(CAPACITOR)),
        ..recipe(
            100,
            &[(CAPACITOR, 1), (MECHANISM, 1), (PANEL, 1)],
            STRIP_YIELD,
        )
    }
}

/// Long mining beam.
pub(crate) fn long_mining_beam() -> BuildRecipe {
    armor_mark(mining_beam())
}
