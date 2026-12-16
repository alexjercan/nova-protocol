//! The spawn values the shipped waystation opens with in the examples. The
//! waystation design is a blueprint, hull and research only; a spawn states
//! its advancement, stock and credits.
//!
//! Include with `#[path = "../shared/waystation.rs"] mod waystation;`.

#![allow(
    dead_code,
    reason = "each example uses part of the shared values, and an include compiles them per example"
)]

use nova_protocol::prelude::*;

/// The advancement a waystation spawn trades at: T2.
pub const ADVANCEMENT: f32 = 0.25;

/// The credits a waystation spawn trades with.
pub const CREDITS: u32 = 5_000;

/// A waystation spawn's opening stock: repair and rescue stock, the two
/// trade goods and enough section parts to rebuild a PDC, a small drive, a
/// controller and three light hull blocks: 80 kg of plates, 8 kg of medkits,
/// 40 kg of food, 300 kg of trade frames and 480 kg of section parts in a
/// 1.7 t hold. The 15 frames are 10 to trade and 5 for the rebuild.
pub fn stock() -> ShipInventoryStock {
    ShipInventoryStock::new(
        [
            ("base/HullPlate", 8),
            ("base/Medkit", 4),
            ("base/Rations", 20),
            ("base/Panel", 6),
            ("base/Frame", 15),
            ("base/Mechanism", 2),
            ("base/Nozzle", 1),
            ("base/Circuit", 2),
        ]
        .map(|(item, count)| (ItemDesignId::from(item), count)),
    )
}
