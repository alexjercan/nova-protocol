//! The Price every item head shows and the unit price a transaction hover
//! reads: what this view deals the item at, then, for a trader's quote, the
//! reference it comes from and the factor applied, `128 cr (120 cr +6.85%)`,
//! the change in its own ink.
//! A trade at the reference, or a view where no trade prices the item, reads
//! the reference figure alone. An owned station or ship deals in nothing,
//! so a view there shows no Price.
//!
//! The figures come from the quote owners and are never recomputed here: a
//! trader's [`PriceQuote`] ([`price`](nova_gameplay::prelude::price)) rounds
//! the anchor times its stock multiplier to a credit per unit, and the hover
//! lists the change, the reference and the multiplier, then that product
//! before the round.

use nova_gameplay::prelude::*;
use nova_ui::prelude::*;

use crate::craft::change_text;

/// What a view prices an item at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ItemPriceType {
    /// No trade prices the item here: the authored reference.
    Reference,
    /// The player's own station or ship, which trades nothing: no Price.
    Owned,
    /// A trade or station service that prices from the reference.
    ReferenceTrade(ItemTradeType, StationPriceMultiplier),
    /// A trade at a quote based on stock or a station's price multiplier.
    Quoted(ItemTradeType, PriceQuote),
}

/// The side of `price` a `trade` pays: the ask for a buy, the bid for a
/// sell.
fn side_cr(price: ItemPrice, trade: ItemTradeType) -> u32 {
    match trade {
        ItemTradeType::Buy => price.ask_cr,
        ItemTradeType::Sell => price.bid_cr,
    }
}

/// A unit's credits and their unit: `105` and `cr`.
fn unit_text(cr: u32) -> (String, String) {
    (cr_digits(cr.into()), "cr".to_string())
}

fn unit_line(cr: u32) -> String {
    format!("{} cr", cr_digits(cr.into()))
}

/// The change a quote's `factor` makes, always signed: `−28%`, `+0%`.
fn signed_change(factor: f64) -> String {
    let change = change_text(factor);
    if change.starts_with(['+', '−']) {
        change
    } else {
        format!("+{change}")
    }
}

impl ItemPriceType {
    /// The credits of one unit this view deals `reference`'s item at; the
    /// bid where no trade prices it, as the reference figure. `None` where an
    /// owned station or ship holds it.
    fn unit_cr(&self, reference: ItemPrice) -> Option<u32> {
        match self {
            Self::Reference => Some(reference.bid_cr),
            Self::Owned => None,
            Self::ReferenceTrade(trade, multiplier) => {
                Some(side_cr(multiplier.apply(reference), *trade))
            }
            Self::Quoted(trade, quote) => Some(side_cr(quote.price, *trade)),
        }
    }

    /// The note after a quote: the reference of the same side dim and the
    /// signed change the trader applied in the info ink, `(120 cr +6.85%)`.
    /// Empty for a price at the reference.
    fn note(&self, reference: ItemPrice) -> FigureNote {
        let Self::Quoted(trade, quote) = self else {
            return FigureNote::default();
        };
        FigureNote::dim(format!("({} ", unit_line(side_cr(reference, *trade))))
            .then(signed_change(quote.multiplier), UiColorType::Info)
            .then(")", TextRole::Label.tone())
    }
}

/// The credits of one unit `design` is dealt at under `price`; `None` for an
/// owned holder.
pub(crate) fn unit_price(design: &ItemDesign, price: &ItemPriceType) -> Option<u32> {
    price.unit_cr(design.reference_price())
}

/// The Price fact of `design` in a view that prices it at `price`, its
/// calculation on hover. `None` where an owned station or ship holds it: no
/// trade sets a price there.
pub(crate) fn price_fact(design: &ItemDesign, price: &ItemPriceType) -> Option<ItemFact> {
    if *price == ItemPriceType::Owned {
        return None;
    }
    let reference = design.reference_price();
    let (value, unit) = unit_text(price.unit_cr(reference)?);
    Some(
        ItemFact::new("Price", value, unit)
            .credit()
            .note(price.note(reference))
            .tip(price_sheet(reference, price)),
    )
}

/// The unit price row of a transaction hover, as the Price fact reads it:
/// the credits of one unit and the quote note. `None` for an owned holder.
pub(crate) fn unit_price_row(
    label: impl Into<String>,
    design: &ItemDesign,
    price: &ItemPriceType,
) -> Option<TooltipRow> {
    let reference = design.reference_price();
    let (value, unit) = unit_text(price.unit_cr(reference)?);
    Some(TooltipRow {
        label: label.into(),
        value,
        unit,
        note: price.note(reference),
        tone: None,
    })
}

/// A row of `cr` credits of one unit, its unit dim.
fn unit_row(label: &str, cr: u32) -> TooltipRow {
    let (value, unit) = unit_text(cr);
    TooltipRow {
        unit,
        ..TooltipRow::new(label, value)
    }
}

/// The Price hover: where the price comes from, as figures only. A quote
/// lists its signed change, the reference and the bounded stock multiplier,
/// then the reference times that multiplier before and after the round to a
/// credit.
fn price_sheet(reference: ItemPrice, price: &ItemPriceType) -> TooltipSheet {
    let rows = match price {
        ItemPriceType::Owned => unreachable!("price_fact shows no Price for an owned holder"),
        ItemPriceType::Reference => vec![
            unit_row("Ref. sell", reference.bid_cr),
            unit_row("Ref. buy", reference.ask_cr),
        ],
        ItemPriceType::ReferenceTrade(trade, multiplier) if multiplier.is_normal() => {
            vec![unit_row("Ref. price", side_cr(reference, *trade))]
        }
        ItemPriceType::ReferenceTrade(trade, multiplier) => vec![
            unit_row("Ref. price", side_cr(reference, *trade)),
            TooltipRow::new(
                "Station multiplier",
                format!("× {}", f32::from(*multiplier)),
            ),
            unit_row("Price", side_cr(multiplier.apply(reference), *trade)),
        ],
        ItemPriceType::Quoted(trade, quote) => {
            let reference_cr = side_cr(reference, *trade);
            let factor = quote.multiplier;
            let rows = vec![
                TooltipRow::new("Price modifier", signed_change(factor)).toned(UiColorType::Info),
                unit_row("Ref. price", reference_cr),
                TooltipRow::new("Price multiplier", format!("× {factor:.4}")),
            ];
            let exact = f64::from(reference_cr) * factor;
            return TooltipSheet {
                title: "Price".to_string(),
                rows,
                total: Some(TooltipRow::new(
                    format!("{reference_cr} × {factor:.4} = {exact:.2}"),
                    unit_line(side_cr(quote.price, *trade)),
                )),
                ..TooltipSheet::default()
            };
        }
    };
    TooltipSheet {
        title: "Price".to_string(),
        rows,
        ..TooltipSheet::default()
    }
}
