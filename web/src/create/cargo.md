# Cargo tables

A cargo table sets starting items and credits. A faction role can name one or more cargo tables, and the world generator uses the world seed to select one table for each generated hull.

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

An item without a `weight` is guaranteed. Each weighted roll picks one entry with replacement. Omit `credits` to start with zero credits. Item IDs must exist, bounds must be ordered, each item maximum must be positive, and each explicit weight must be positive.

The `consts cargo` formulas scale rolled credits and quantities by civilization advancement. A station uses each item's scaled midpoint as its scarcity target (separate from its rolled starting stock). Cargo tables do not set restock rates or job offers.

When a visitor docks, it can sell stock above its target into station shortfalls and buy surplus station stock up to its own target. Each unit trades at the live scarcity price, limited by available stock, credits, cargo capacity, and local trade law.

<a id="asteroid-drops"></a>
### Asteroid mining cargo drops

An asteroid spawn names a `.nova` asteroid in `design`. Each matching `OnAsteroidMined` handler can spawn a canister with `spawn_canister(cargo = ...)`. Use `filter asteroid(id = ...)` to limit the rule to one design. Global `world` rules apply only in session-seeded generated worlds; other scenarios must declare their own rule. The table rolls once for each corner removed by the mining beam. A beam still cuts an asteroid without a reward rule, emitting `OnMined` on each cut and creating cargo only when a reward rule matches.

### Destroyed ships

An engine `OnDestroyed` rule with `spawn_canister(cargo = entity.cargo)` ejects a destroyed ship's cargo. The base rule belongs to `world`; a fixed-seed or void scenario must declare its own rule if destroyed ships should eject cargo. Neutralization and station drops have separate rules.

The base asteroids, their ore tables, and their handlers live in `assets/base/asteroids/base.nova`. Base ship and station cargo tables live in `assets/base/cargo/base.nova`. Declare cargo tables in `.nova`; the loader rejects RON `Cargo` items, and `content migrate` converts them.
