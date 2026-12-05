# Production slots: unlimited purchases at a rising price

- STATUS: CLOSED
- PRIORITY: 100
- TAGS: v0.19.0

## User facts
- Owner, 2026-12-01: production slots take unlimited purchases, with no
  cap of 4, at an increasing price.
- Use the existing pricing curve and extend it; no arbitrary new curve.
- Guard overflow explicitly; never wrap. Affordable credits, capacity and
  save stay valid. No eager infinite allocation, and no arbitrary cap
  disguised as unlimited; u32 representability is a valid fail-loud limit.

## Agent findings
- Cap: `StationEconomyRule::max_slots` and `next_slot_price_cr`
  (`crates/nova_gameplay/src/market.rs:247-261`): `1 + slot_prices_cr.len()`.
- Buy: `buy_slot` (`crates/nova_world_base/src/station_ledger.rs:395`).
- Content: `SLOT_PRICES_CR` = [10000, 15000, 25000]
  (`crates/nova_authoring/src/base_content/market.rs:70`); lint
  (`market.rs:941-955`): each above 0, none under the one before.
- UI: Stations detail "Slot n of m" and Buy slot
  (`crates/nova_interface/src/stations/detail.rs:441`,
  `stations/view.rs:543`); Production detail `slots: (len, max)`
  (`production/view.rs:340,405`).
- Docs: `web/src/wiki/interface.md:331` ("up to 4 slots"),
  `web/src/create/prices.md:144,170`, CHANGELOG `[Unreleased]` line 54.

## Decisions
- Owner 2026-12-01 (option A): keep the authored prefix; past the list each
  slot costs the last price plus the last step once more per slot (base:
  10k, 15k, 25k, then 35k, 45k, ...). Lint: at least 2 entries, none under
  the one before, last above the one before. A price past `u32::MAX`
  refuses Buy loudly; nothing wraps. `max_slots` dies.

## Delivery (source, unchecked until the cargo gate opens)
- `StationEconomyRule::next_slot_price_cr` (u128 checked math), lint and
  its existing test; `buy_slot` refusal names the u32 limit.
- UI: Stations "Slot n", Production detail "/ n"; `max_slots` deleted.
- Existing ledger test updated to the uncapped rule; `production_sandbox`
  walk asserts Buy slot stays for slot 5 at 35,000 cr.
- Docs: wiki Stations block, `web/src/create/prices.md`, CHANGELOG entry.
  Base content unchanged, no regeneration.

## Done when
- A station buys slot after slot at a rising price while credits allow.
- A price past u32 refuses loudly; nothing wraps.
- UI, docs and changelog name no cap.

## Verification (2026-12-01, HEAD 8edac0709 + dirty tree)
- Unit: `a_station_buys_slots_at_rising_prices_past_the_list_until_the_price_leaves_u32`
  ok (10k, 15k, 25k, 35k, 45k bought; next 55,000; past u32 refused, books
  unchanged). Price lint test ok. `content lint`: 0 errors.
- Walk `production_sandbox` (sandboxed Xvfb, lavapipe): "PASS Buy slot buys
  slot 4" and "PASS Buy slot stays up for slot 5 at 35,000 cr".
  Artifacts: /tmp/nova-priority-production/walks/production_sandbox.
