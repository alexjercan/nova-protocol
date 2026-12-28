//! The Credits block of a Stations or Ships detail: one amount, In and Out
//! between the hull the player controls and another hull of the player's.
//!
//! The amount runs from 0 to the larger balance, so Max fills to the side
//! that holds more. In moves the amount from the player to the other hull,
//! Out from the other hull to the player. The verb of a side that cannot pay
//! the amount disables, and the other hull's balance turns red while it
//! cannot; a verb whose receiving side would overflow disables too.
//!
//! The pane keeps the amount and names the command a press raises
//! ([`spawn_credits`]); its handler checks the move again.

use bevy::{ecs::observer::IntoEntityObserver, prelude::*, ui_widgets::Activate};
use nova_gameplay::prelude::*;
use nova_sound::prelude::{SoundBank, UiSfx};
use nova_ui::prelude::*;

use crate::{
    observe::{CreditsBlockView, VerbView},
    pane::gated_verb,
};

/// The width of the amount field: a balance runs to eight figures.
const FIELD_W: f32 = 96.0;

/// The two balances the picker moves credits between.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CreditPicker {
    /// The other hull's balance: a station's or a ship's.
    pub(crate) hull_cr: u32,
    /// The player ship's balance.
    pub(crate) player_cr: u32,
}

impl CreditPicker {
    /// The top of the amount: the larger balance.
    pub(crate) fn max(self) -> u32 {
        self.hull_cr.max(self.player_cr)
    }

    /// The player cannot pay `amount` In.
    pub(crate) fn player_short(self, amount: u32) -> bool {
        amount > self.player_cr
    }

    /// The other hull cannot pay `amount` Out.
    pub(crate) fn hull_short(self, amount: u32) -> bool {
        amount > self.hull_cr
    }

    /// In can move `amount` to the other hull.
    pub(crate) fn can_in(self, amount: u32) -> bool {
        amount > 0 && !self.player_short(amount) && self.hull_cr.checked_add(amount).is_some()
    }

    /// Out can move `amount` to the player.
    pub(crate) fn can_out(self, amount: u32) -> bool {
        amount > 0 && !self.hull_short(amount) && self.player_cr.checked_add(amount).is_some()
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

/// What tells one pane's Credits block from another's.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CreditsBlock {
    /// The word before the other hull's balance.
    pub(crate) label: &'static str,
    /// The name prefix of the amount row's parts.
    pub(crate) amount: &'static str,
    /// The name of In.
    pub(crate) inward: &'static str,
    /// The name of Out.
    pub(crate) outward: &'static str,
}

impl CreditsBlock {
    /// The verbs, left to right: name, word, and whether it moves credits in
    /// to the other hull.
    fn verbs(self) -> [(&'static str, &'static str, bool); 2] {
        [(self.inward, "In", true), (self.outward, "Out", false)]
    }

    /// The block as [`spawn_credits`] draws it at `amount`.
    pub(crate) fn view(self, picker: CreditPicker, amount: u32) -> CreditsBlockView {
        CreditsBlockView {
            balance: format!("{} cr", cr_digits(u64::from(picker.hull_cr))),
            short: picker.hull_short(amount),
            amount,
            field: format!("{}Field", self.amount),
            max: format!("{}Max", self.amount),
            verbs: self
                .verbs()
                .into_iter()
                .filter_map(|(name, word, inward)| {
                    VerbView::gated(
                        word,
                        name.to_string(),
                        &picker.gate(inward, amount),
                        String::new(),
                    )
                })
                .collect(),
        }
    }
}

/// The amount row of a Credits block, with the balances it moves between.
#[derive(Component)]
pub(crate) struct CreditsRow(CreditPicker);

/// Marks the head's balance, red while it is short.
#[derive(Component)]
pub(crate) struct CreditsFigure;

/// Marks a Credits verb: In (true) or Out (false).
#[derive(Component)]
pub(crate) struct CreditsVerb(bool);

/// Spawn the block `credits`: the other hull's balance in the head, then the amount row
/// at `amount`, In and Out. The player's balance is the interface title
/// row's. `keep` stores a changed amount in the pane; a verb writes the
/// message `raise` makes of the credits moved, negative for Out.
pub(crate) fn spawn_credits<M: Message, Marker>(
    panel: &mut ChildSpawnerCommands,
    credits: CreditsBlock,
    picker: CreditPicker,
    amount: u32,
    keep: impl IntoEntityObserver<Marker>,
    raise: impl Fn(i64) -> M + Clone + Send + Sync + 'static,
) {
    panel.spawn(block()).with_children(|block| {
        spawn_block_header(block, "Credits", "", |slot| {
            slot.spawn(head_label(credits.label));
            slot.spawn((
                CreditsFigure,
                value_unit(cr_digits(u64::from(picker.hull_cr)), "cr"),
                Short(picker.hull_short(amount)),
            ));
        });
        block
            .spawn((
                CreditsRow(picker),
                amount_row(
                    AmountSpec::new(credits.amount)
                        .without_top()
                        .field_width(FIELD_W),
                ),
            ))
            .insert(Amount {
                value: amount,
                min: 0,
                max: picker.max(),
            })
            .observe(keep)
            .with_children(|row| {
                for (name, label, inward) in credits.verbs() {
                    let raise = raise.clone();
                    gated_verb(
                        row,
                        name.to_string(),
                        ButtonSpec::control(label),
                        picker.gate(inward, amount),
                    )
                    .insert(CreditsVerb(inward))
                    .observe(
                        move |_activate: On<Activate>,
                              q_row: Query<&Amount, With<CreditsRow>>,
                              mut writer: MessageWriter<M>,
                              bank: Option<Res<SoundBank<UiSfx>>>,
                              mut commands: Commands| {
                            let Ok(amount) = q_row.single() else {
                                return;
                            };
                            let moved = i64::from(amount.value);
                            writer.write(raise(if inward { moved } else { -moved }));
                            play_menu_select(&mut commands, bank.as_deref());
                        },
                    );
                }
            });
    });
}

/// Keep the Credits row in step with its amount: the balance red while the
/// other hull cannot pay it, each verb disabled while it cannot move it. A
/// changed balance rebuilds the block.
pub(crate) fn sync_credits(
    q_row: Query<(&Amount, &CreditsRow)>,
    mut q_figure: Query<&mut Short, With<CreditsFigure>>,
    mut q_verbs: Query<(&mut VerbGate, &CreditsVerb)>,
) {
    let Ok((amount, CreditsRow(picker))) = q_row.single() else {
        return;
    };
    for mut short in &mut q_figure {
        short.set_if_neq(Short(picker.hull_short(amount.value)));
    }
    for (mut gate, verb) in &mut q_verbs {
        gate.set_if_neq(picker.gate(verb.0, amount.value));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PICKER: CreditPicker = CreditPicker {
        hull_cr: 50_000,
        player_cr: 49_990_000,
    };

    #[test]
    fn max_fills_to_the_larger_side() {
        assert_eq!(PICKER.max(), 49_990_000);
        let rich_hull = CreditPicker {
            hull_cr: 80_000,
            player_cr: 12_000,
        };
        assert_eq!(rich_hull.max(), 80_000);
    }

    #[test]
    fn an_amount_the_hull_cannot_pay_reddens_it_and_disables_out() {
        let amount = 60_000;
        assert!(PICKER.hull_short(amount));
        assert!(!PICKER.can_out(amount));
        assert!(!PICKER.player_short(amount));
        assert!(PICKER.can_in(amount));
    }

    #[test]
    fn an_amount_the_player_cannot_pay_disables_in() {
        let picker = CreditPicker {
            hull_cr: 80_000,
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
        assert!(!PICKER.hull_short(0));
    }

    #[test]
    fn a_transfer_that_would_overflow_the_receiver_is_disabled() {
        let picker = CreditPicker {
            hull_cr: u32::MAX - 5,
            player_cr: 100,
        };
        assert!(!picker.can_in(10));
        assert!(picker.can_in(5));
    }
}
