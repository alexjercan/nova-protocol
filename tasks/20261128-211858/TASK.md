# Scenario interface features: turn off what a scenario does not use

- STATUS: CLOSED
- PRIORITY: 41
- TAGS: v0.19.0, interface, scenario

## User facts
- Owner, 2026-11-28: scenarios should be able to turn off interface
  features they do not need. Examples: Factions, Jobs and probably
  Stations are not needed in a scenario. Inventory may be needed. The
  Map is needed, but without Sectors, because a scenario has no sectors.
- Design first: a design page in this folder decides which features a
  scenario can turn off and how, before any build.
- Earlier owner rules that apply: no Save in scenarios or tutorials;
  UI implies state with no prose; plain labels; the theme owns every
  look; explicit authoring, no silent defaults (a missing field or an
  unknown id fails at lint, then load); no backwards compatibility.

## Decisions
- Owner, 2026-11-28: a generated world (the open world, of any size)
  always shows every interface feature, with no list. A generated world
  that carries an `interface` list is an Error at lint and at load.
- Owner, 2026-11-28: the ship layout stays unchanged in a scenario. A
  lost section is rebuilt only as the same section in its own slot, from
  a held part or hold plates. Fitting a different section or using a
  free slot is Refit only.
- Owner, 2026-11-28: every other decision on the design page (version 4)
  is approved as recommended. The world type in `ScenarioConfig.world`
  sets the features. `world: Void((interface: [..]))` is required, lists
  only Map, Ship, Inventory and Craft, and `[]` is valid. An open-world id
  in a void list is an Error at lint and at start. One closed enum
  `InterfaceFeatureType` (11 ids) in `nova_gameplay`; an
  `InterfaceFeatures` resource from the loader. A hidden feature is gone
  and no link opens it. A one-sector world is its own task, not this one.

## Delivery
1. Map every interface tab, Map view and HUD part a scenario shows
   today: its owner (path:line), what it reads, and whether it works
   without the open world (no sectors, no stations ledger, no jobs).
2. Inventory the base scenarios and tutorials: which features each
   uses.
3. Design page `DESIGN-scenario-features.html` in this folder: options
   for where the switch lives (scenario content field, derived from
   what the world holds, or both), the authoring shape and its lint,
   what a hidden feature looks like (tab gone, not disabled), keys and
   ribbon chips that open a hidden tab, mods, and frames of today's
   scenario interface in both themes.
4. Build after approval.

## Verification
- Frames from small xvfb examples in both themes, silent (empty ALSA
  config), never the full game.
- Lint refuses an unknown feature id; a unit test per rule.

## Done when
- A void scenario names the features it shows, a generated world shows
  every feature, the interface shows only those, and no key or chip
  opens a hidden one.
