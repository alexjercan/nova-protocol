# Rename player-facing Standing to Relation

- STATUS: CLOSED
- PRIORITY: 0
- TAGS: v0.19.0

## User feedback (verbatim)

```text
- overall idea -> rename "standing" with "relation" I think "standing" sounds like clanker garbage and the real way of saying ally,neutral,enemy is "relation"
```

## Verification

- Factions and wiki changes are in `e461ec171` and `56db00f8f`; Map changes are in `11fddb55b`.
- Accepted isolated proof checked Ally, Neutral, and Enemy in Factions and Map. The final Map keeps Relation in Local and uses the legend in Sectors. Local report: `/tmp/claude-1000/relation-499/report/index.html`.
- This closes the label change only. Diplomacy, save data, and the separate Factions detail redesign are unchanged by this rename.

## Done when

- Player-facing labels for Ally, Neutral, and Enemy use Relation instead of Standing where the label remains. Update affected help and wiki text.
- The rename does not change diplomacy rules or saved data. Check all three relation states in affected views.
