//! The Price every item head shows and the unit price a transaction hover
//! reads: what this view deals the item at, then, for a trader's quote, the
//! reference it comes from and the factor applied, `128 cr (120 cr +6.85%)`,
//! the change in its own ink.
//! A trade at the reference, or a view where no trade prices the item, reads
//! the reference figure alone. An owned station or ship deals in nothing,
//! so a view there shows no Price.
//!
//! The figures come from the quote owners and are never recomputed here: a
//! generated trader's [`PriceQuote`] ([`price`](nova_gameplay::prelude::price))
//! rounds the reference times its factor to a credit per lot, and the hover
//! lists the change, the reference and each factor, then that product before
//! the round.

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
    /// A trade at the authored reference: an authored trader, or a Place or
    /// a Rebuild buying the parts the station holds.
    AtReference(ItemTradeType),
    /// A trade at a generated trader's quote.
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

/// The side of `factor` a `trade` takes.
fn side_factor(factor: PriceFactor, trade: ItemTradeType) -> f32 {
    match trade {
        ItemTradeType::Buy => factor.ask,
        ItemTradeType::Sell => factor.bid,
    }
}

/// A lot's credits and their unit: `105` and `cr`, or `1` and `cr / 10` for
/// a lot of more than one.
pub(crate) fn lot_text(cr: u32, lot: u32) -> (String, String) {
    let unit = if lot == 1 {
        "cr".to_string()
    } else {
        format!("cr / {}", cr_digits(lot.into()))
    };
    (cr_digits(cr.into()), unit)
}

fn lot_line(cr: u32, lot: u32) -> String {
    let (value, unit) = lot_text(cr, lot);
    format!("{value} {unit}")
}

/// The change a quote's `factor` makes, always signed: `−28%`, `+0%`.
fn signed_change(factor: f32) -> String {
    let change = change_text(f64::from(factor));
    if change.starts_with(['+', '−']) {
        change
    } else {
        format!("+{change}")
    }
}

impl ItemPriceType {
    /// The credits of one lot this view deals `reference`'s item at; the bid
    /// where no trade prices it, as the reference figure. `None` where an
    /// owned station or ship holds it.
    fn lot_cr(&self, reference: ItemPrice) -> Option<u32> {
        match self {
            Self::Reference => Some(reference.bid_cr),
            Self::Owned => None,
            Self::AtReference(trade) => Some(side_cr(reference, *trade)),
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
        FigureNote::dim(format!(
            "({} ",
            lot_line(side_cr(reference, *trade), reference.lot)
        ))
        .then(
            signed_change(side_factor(quote.total, *trade)),
            UiColorType::Info,
        )
        .then(")", TextRole::Label.tone())
    }
}

/// The credits of one lot `design` is dealt at under `price`, and the lot;
/// `None` for a craft-only item or an owned holder.
pub(crate) fn lot_price(design: &ItemDesign, price: &ItemPriceType) -> Option<(u32, u32)> {
    let reference = design.reference_price()?;
    Some((price.lot_cr(reference)?, reference.lot))
}

/// The Price fact of `design` in a view that prices it at `price`, its
/// calculation on hover. A craft-only item has no price and says so. `None`
/// where an owned station or ship holds it: no trade sets a price there.
pub(crate) fn price_fact(design: &ItemDesign, price: &ItemPriceType) -> Option<ItemFact> {
    if *price == ItemPriceType::Owned {
        return None;
    }
    let Some(reference) = design.reference_price() else {
        return Some(
            ItemFact::new("Price", "None", "")
                .note(FigureNote::dim("(craft only)"))
                .tip(TooltipSheet::note(
                    "Price",
                    "No market trades this item; only a craft makes it.",
                )),
        );
    };
    let (value, unit) = lot_text(price.lot_cr(reference)?, reference.lot);
    Some(
        ItemFact::new("Price", value, unit)
            .credit()
            .note(price.note(reference))
            .tip(price_sheet(reference, price)),
    )
}

/// The unit price row of a transaction hover, as the Price fact reads it:
/// the credits of one lot and the quote note. `None` for a craft-only item
/// or an owned holder.
pub(crate) fn unit_price_row(
    label: impl Into<String>,
    design: &ItemDesign,
    price: &ItemPriceType,
) -> Option<TooltipRow> {
    let reference = design.reference_price()?;
    let (value, unit) = lot_text(price.lot_cr(reference)?, reference.lot);
    Some(TooltipRow {
        label: label.into(),
        value,
        unit,
        note: price.note(reference),
        tone: None,
    })
}

/// A row of `cr` credits of one `lot`, its unit dim.
fn lot_row(label: &str, cr: u32, lot: u32) -> TooltipRow {
    let (value, unit) = lot_text(cr, lot);
    TooltipRow {
        unit,
        ..TooltipRow::new(label, value)
    }
}

/// The Price hover: where the price comes from, as figures only. A quote
/// lists its signed change, the reference, each market factor and the
/// clamp, then the reference times the applied factor before and after the
/// round to a credit.
fn price_sheet(reference: ItemPrice, price: &ItemPriceType) -> TooltipSheet {
    let rows = match price {
        ItemPriceType::Owned => unreachable!("price_fact shows no Price for an owned holder"),
        ItemPriceType::Reference => vec![
            lot_row("Ref. sell", reference.bid_cr, reference.lot),
            lot_row("Ref. buy", reference.ask_cr, reference.lot),
        ],
        ItemPriceType::AtReference(trade) => vec![lot_row(
            "Ref. price",
            side_cr(reference, *trade),
            reference.lot,
        )],
        ItemPriceType::Quoted(trade, quote) => {
            let reference_cr = side_cr(reference, *trade);
            let factor = side_factor(quote.total, *trade);
            let factor_row = |label: &str, factor: PriceFactor| {
                TooltipRow::new(label, format!("× {:.4}", side_factor(factor, *trade)))
            };
            let mut rows = vec![
                TooltipRow::new("Price modifier", signed_change(factor)).toned(UiColorType::Info),
                lot_row("Ref. price", reference_cr, reference.lot),
                factor_row("Stock", quote.scarcity),
                factor_row("Cluster", quote.cluster),
                factor_row("Civilization", quote.civilization),
            ];
            if quote.clamped {
                rows.push(TooltipRow::new("Limit", format!("× {factor:.4}")));
            }
            let exact = f64::from(reference_cr) * f64::from(factor);
            return TooltipSheet {
                title: "Price".to_string(),
                rows,
                total: Some(TooltipRow::new(
                    format!("{reference_cr} × {factor:.4} = {exact:.2}"),
                    lot_line(side_cr(quote.price, *trade), reference.lot),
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
