# Cargo tables

A cargo table sets starting items and credits. A faction role can name one
or more tables. A generated hull draws one table from its role using the
world seed.

```nova
cargo example/supply {
  credits = 80..160
  items = [
    { item = example/rations, qty = 4..12 },
    { item = example/medkit, qty = 1..3, weight = 2 },
    { item = example/repair_kit, qty = 1, weight = 1 },
  ]
  rolls = 1
}
```

An item without a weight is guaranteed. Each weighted roll picks one entry
with replacement. Omit credits to start with zero credits. Item IDs must
exist. Bounds must be ordered, an item maximum must be positive, and each
explicit weight must be positive.

The `consts cargo` formulas scale rolled credits and quantities by
civilization advancement. A station's scarcity target for each item is its
scaled midpoint, not the result of its opening stock roll. Cargo tables do
not set restock rates or post jobs.

On docking, a visitor can sell stock above its target into station shortfalls
and buy from station surpluses up to its own target. Each unit trades at the
live scarcity price, subject to available stock, credits, hold space, and
local trade law.

### Asteroid drops

A scenario rock names a `.nova` asteroid in its `design`. A cut pays from the
cargo table of each global `on OnAsteroidMined` handler whose
`filter asteroid(id = ...)` names that asteroid and whose action is
`spawn_canister(cargo = ...)`. The table rolls once for each corner the pulse
removes. An asteroid with no such handler is barren: a beam refuses it.

The base asteroids, their one-ore tables and their handlers are in
`assets/base/asteroids/base.nova`. The base ship and station tables are in
`assets/base/cargo/base.nova`. Cargo is `.nova` only: a RON `Cargo` item is
refused, and `content migrate` moves it.
