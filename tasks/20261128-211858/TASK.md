# Scenario interface features: turn off what a scenario does not use

- STATUS: OPEN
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
None yet. The owner approves the design page first.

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
- A scenario names the features it shows, the interface shows only
  those, and no key or chip opens a hidden one.
