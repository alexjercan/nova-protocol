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
/// 40 kg of food, 250 kg of salvage and 480 kg of section parts in a 1.7 t
/// hold.
pub fn stock() -> ShipInventoryStock {
    ShipInventoryStock::new(
        [
            ("HullPlate", 8),
            ("Medkit", 4),
            ("Rations", 20),
            ("SalvagedParts", 10),
            ("Panel", 6),
            ("Frame", 5),
            ("Mechanism", 2),
            ("Nozzle", 1),
            ("Circuit", 2),
        ]
        .map(|(item, count)| (ItemDesignId::from(item), count)),
    )
}
