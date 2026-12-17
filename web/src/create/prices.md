# Market pricing

## How a trader prices

A live market prices items from their equilibrium anchors. Prices rise as
stock falls below target and fall as stock rises above target. The spread
separates the bid from the ask. A market uses an effective target of 50 for
an item it does not keep.

A `.nova` station with `spawn_station(..., cargo = ...)` starts with rolled
stock and credits. Its targets are the scaled midpoints from its cargo
table, not the rolled quantities. A bulk Buy or Sell totals the unit quotes
at successive stock levels. Partners without a market use reference prices.

## Pricing constants

Declare v5 pricing constants in a `.nova` file listed in the bundle manifest:

```nova
consts pricing {
  labor_rate_per_sec = 0.5
  bid_ask_spread = 0.08
  scarcity_curve = 0.8
  empty_stock_buffer = 0.25
  price_mult_range = 0.4..2.5
}
```

The empty-stock buffer keeps prices finite at zero stock. The scarcity curve
sets how strongly stock affects prices. The multiplier range bounds that
change before the spread is applied. The labor rate is used to calculate
recipe-derived anchors in `.nova` content.

A `.nova` item with no `target_price_cr` that one single-output recipe
makes takes a derived anchor: the recipe's input anchors plus its labor,
divided by its output count. Every item needs an anchor: an item with no
`target_price_cr` and no such recipe of priced inputs is an error
(`unpriced_item`).

A price is a reference value, not a promise of stock. No generated station
stock, ship cargo or job pool draws an item of category `research`, so
recipes alone make one; a market buys and sells one you hold like any other
item.

## Station economy

Stock recovery, job offer windows, worker rates and slot prices are engine
rules. The pricing constants do not change them.
