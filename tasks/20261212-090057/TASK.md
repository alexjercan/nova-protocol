# Redesign the public modding API from first principles

- STATUS: OPEN
- PRIORITY: 100
- TAGS: v0.19.0

## User facts

- Design a replacement public API. Clean, simple authoring takes priority over compatibility with the current game or API. The old interface will be removed; no aliases, migration, or fallback paths.
- Items define items. Recipes define inputs, outputs, and work, not tier, crafting site, or prices. Compare standalone recipes with recipes nested under items.
- Research effects can unlock recipes. Derive which recipes are locked from those effects, not recipe flags.
- Loot and stock tables describe what can appear on ships and at stations. Do not encode acquisition or trade as item variants such as `Traded`, `Untraded`, or `CraftOnly`.
- Explore optional desired item prices with runtime prices derived from scarcity. Keep economic policy separate from the recipe.
- Cover starter roles and ships, faction concepts, station and ship designs, structures, research, loot and stock, and events as one world-authoring model.

## Delivery

- Produce a self-contained HTML design for owner review before implementation. Show concise author-facing examples that describe one coherent small world, connections between definitions, which rules the game derives, and open decisions.
- Treat format, naming, nesting, economic formulas, and validation rules as proposals until approved. Leave the current game and concurrent Craft work untouched.

## Done when

- Owner reviews a coherent HTML proposal and resolves the API choices needed for implementation. No production implementation is authorized by this design task.
