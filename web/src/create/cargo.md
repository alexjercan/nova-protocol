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

A scenario rock names a `.nova` asteroid in its `design`. Each applicable
`OnAsteroidMined` handler can pay out a table with `spawn_canister(cargo = ...)`.
Use `filter asteroid(id = ...)` to limit the rule to one design. World rules
apply only in session-seeded generated worlds; other scenarios need their
own rule to pay. The table rolls once for each corner the pulse
removes. A beam still cuts a rock with no matching reward rule. Each cut
reports `OnMined`, but creates no cargo unless a reward rule applies.

### Destroyed ships

An engine `OnDestroyed` rule with `spawn_canister(cargo = entity.cargo)`
ejects a destroyed ship's hold. The base rule belongs to `world`; a fixed-seed
or void scenario must declare its own rule if its destroyed ships should eject
cargo. Neutralization and station drops are separate.

The base asteroids, their one-ore tables and their handlers are in
`assets/base/asteroids/base.nova`. The base ship and station tables are in
`assets/base/cargo/base.nova`. Cargo is `.nova` only: a RON `Cargo` item is
refused, and `content migrate` moves it.
