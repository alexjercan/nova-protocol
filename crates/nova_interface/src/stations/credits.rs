//! The Credits picker of an owned station: one amount, In and Out.
//!
//! The amount runs from 0 to the larger balance, so Max fills to the side
//! that holds more. In moves the amount from the player to the station, Out
//! from the station to the player. The verb of a side that cannot pay the
//! amount disables, and the station's balance turns red while it cannot; a
//! verb whose receiving side would overflow disables too.

use nova_ui::prelude::VerbGate;

/// The two balances the picker moves credits between.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CreditPicker {
    /// The station's balance.
    pub(crate) station_cr: u32,
    /// The player ship's balance.
    pub(crate) player_cr: u32,
}

impl CreditPicker {
    /// The top of the amount: the larger balance.
    pub(crate) fn max(self) -> u32 {
        self.station_cr.max(self.player_cr)
    }

    /// The player cannot pay `amount` In.
    pub(crate) fn player_short(self, amount: u32) -> bool {
        amount > self.player_cr
    }

    /// The station cannot pay `amount` Out.
    pub(crate) fn station_short(self, amount: u32) -> bool {
        amount > self.station_cr
    }

    /// In can move `amount` to the station.
    pub(crate) fn can_in(self, amount: u32) -> bool {
        amount > 0 && !self.player_short(amount) && self.station_cr.checked_add(amount).is_some()
    }

    /// Out can move `amount` to the player.
    pub(crate) fn can_out(self, amount: u32) -> bool {
        amount > 0 && !self.station_short(amount) && self.player_cr.checked_add(amount).is_some()
    }

    /// The gate of In (`inward`) or Out at `amount`: ready while it can move
    /// the amount, else disabled.
    pub(crate) fn gate(self, inward: bool, amount: u32) -> VerbGate {
        let ready = if inward {
            self.can_in(amount)
        } else {
            self.can_out(amount)
        };
        if ready {
            VerbGate::Ready
        } else {
            VerbGate::Disabled
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PICKER: CreditPicker = CreditPicker {
        station_cr: 50_000,
        player_cr: 49_990_000,
    };

    #[test]
    fn max_fills_to_the_larger_side() {
        assert_eq!(PICKER.max(), 49_990_000);
        let rich_station = CreditPicker {
            station_cr: 80_000,
            player_cr: 12_000,
        };
        assert_eq!(rich_station.max(), 80_000);
    }

    #[test]
    fn an_amount_the_station_cannot_pay_reddens_it_and_disables_out() {
        let amount = 60_000;
        assert!(PICKER.station_short(amount));
        assert!(!PICKER.can_out(amount));
        assert!(!PICKER.player_short(amount));
        assert!(PICKER.can_in(amount));
    }

    #[test]
    fn an_amount_the_player_cannot_pay_disables_in() {
        let picker = CreditPicker {
            station_cr: 80_000,
            player_cr: 12_000,
        };
        assert!(picker.player_short(50_000));
        assert!(!picker.can_in(50_000));
        assert!(picker.can_out(50_000));
    }

    #[test]
    fn a_zero_amount_moves_nothing_either_way() {
        assert!(!PICKER.can_in(0));
        assert!(!PICKER.can_out(0));
        assert!(!PICKER.player_short(0));
        assert!(!PICKER.station_short(0));
    }

    #[test]
    fn a_transfer_that_would_overflow_the_receiver_is_disabled() {
        let picker = CreditPicker {
            station_cr: u32::MAX - 5,
            player_cr: 100,
        };
        assert!(!picker.can_in(10));
        assert!(picker.can_in(5));
    }
}
