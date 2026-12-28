# Market pricing

<a id="how-a-trader-prices"></a>
## How a station sets its prices

A live market prices items from their equilibrium reference prices. Prices rise when stock falls below target and fall when stock rises above target. The spread sets the difference between bid and ask prices. A market uses an effective target of 50 units for items it does not normally stock.

A `.nova` station spawned with `spawn_station(..., cargo = ...)` rolls its starting stock and credits. Its stock targets come from the cargo table's scaled midpoints rather than the rolled quantities. A bulk Buy or Sell totals the unit prices across each successive stock level. Trade partners without a market use reference prices.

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

`empty_stock_buffer` keeps prices finite at zero stock. `scarcity_curve` controls how strongly stock levels affect prices. `price_mult_range` bounds that multiplier before the spread is applied. `labor_rate_per_sec` calculates derived reference prices for crafted items in `.nova` content.

For a `.nova` item without `target_price_cr`, the compiler derives its reference price from a single-output recipe that makes it: input reference prices plus labor cost, divided by output count. Every item needs an explicit or derived price; otherwise lint reports `unpriced_item`.

A reference price applies even when no station stocks the item. Generated station stock, ship cargo, and job pools exclude items in the `research` category—players craft them and can still sell or buy them at markets once held.

## Station economy

The engine controls stock recovery, job offer windows, worker rates, and production slot prices independently of pricing constants.
