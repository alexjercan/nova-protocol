# Update the UI

- STATUS: CLOSED
- PRIORITY: 0
- TAGS: backlog

## Design reference

Use the six HTML designs in this task as the in-game UI target. Start with
[Inventory Trade](mock-inventory-trade.html) for style, item facts and shared
hover copy. Use [Inventory Craft](mock-inventory-craft.html) for the top-down
plan and recipe alignment. See [Hull Catalogue](hull-catalog.html),
[Hull Sections](hull-sections.html), [Production](production.html), and
[Research](research.html) for their pane-specific layouts.

## Delivery

- Share item and section facts, title overflow, recipe rows, and tooltips.
  Show applicable facts in Status, Type, Size, Weight, Ref. price order.
  Use `Weight per unit of this item.` for the Weight fact and copy the Ref.
  price hover from Trade. Keep titles and recipe items on one line with
  ellipsis and full-name hover. Credits are white unless an existing state
  explicitly marks a shortage.
- Match Trade and Craft, including a single visible recipe in the Craft area
  rather than a duplicate below the description. Keep live execution plans
  separate from item identity and preserve actions and transfer behavior.
- Match Hull Catalogue and Hull Sections. Group the Place recipe output icon,
  quantity and name; truncate instead of wrapping. Omit sourcing footers from
  Place-recipe item hovers. Align the Repair arrow and omit the extra `+` above
  the Remove/refund arrow without changing refunds or removal rules.
- Match Production and Research, including compact effect hovers and shared
  tooltip spacing. Audit Storage ownership separately before revising its
  effect copy; the mock does not define the mechanic.
- Share Total time presentation across callers. Match the mock's plain s-value
  and calculation hover, not a separate inline percentage. The hover must
  describe the modifiers and steps applied by the live plan; do not imply one
  rate for a mixed plan or present unavailable time as zero.

## Verification

Compare all six in-game panes against their matching designs at wide and narrow
widths. Use isolated Xvfb and startup-silent audio. Check long titles and recipe
names, full-name hover, available and blocked plans, and the unchanged actions.
The mock fixtures do not authorize changes to gameplay, timing, payment,
notifications, or Save/Load.

