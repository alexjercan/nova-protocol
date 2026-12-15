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

### RON asteroid drops

A RON asteroid looks up the cargo table `asteroid/<kind>`. A mineable kind
lists one guaranteed item with quantity `(1, 1)`, paid for each corner removed.
An empty table marks a barren kind. A missing table is invalid. These tables
must not set credits or weighted rolls. Asteroid blueprints declared in `.nova`
use their `OnAsteroidMined` handlers instead.

The base ship and station tables are `.nova`, in `assets/base/cargo/base.nova`.
The base asteroid drop tables stay RON, in `assets/base/cargo/base.content.ron`,
because the base scenarios place RON asteroids.
