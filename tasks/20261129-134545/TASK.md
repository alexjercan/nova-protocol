# Small gaps: ore icons, Mine keeps its ore, AP tag, TTI frame

- STATUS: CLOSED
- PRIORITY: 40
- TAGS: v0.19.0

## User facts
- Owner, 2026-11-29: "do the four small gaps first".

## Agent findings
- Ore select: every ore option shows the same glyph, because the option
  icon is the item's category icon and all ores share one category
  (`crates/nova_interface/src/ships/view.rs:218`, `ore_options` :936).
- Idle forgets the ore: `WorkerRunType::Idle` has no ore, so a miner
  set to Idle and back to Mine starts on `MineOreType::Nearest`
  (`view.rs:224`).
- The `AP` tag on the speed chip reads soft while the chip scales up
  during a burn (`crates/nova_hud/src/flight_status.rs:192`).
- The target inset lock lines have no frame that shows the TTI form of
  line 2 (distance, closing speed, TTI).

## Delivery
1. Ore options show a distinct look per ore from the game's own art.
2. A miner keeps its picked ore across Idle; the ore saves.
3. The `AP` tag stays crisp at every chip scale.
4. Frames of the lock lines with TTI, both themes; fix any defect seen.

## Verification
- Frames in both themes from small xvfb examples, silent.
- A unit or ECS test for the kept ore, and save_continuity passes.

## Delivered
- Ore tones and the kept ore: 0550cb71f. The kept ore lives on the
  station books (`WorkerRecord.ore`).
- AP tag: b8f6c1baf (the chip grows by layout, not a transform).
- TTI lock lines: frames in both themes, no defect, no code change.

## Done when
- All four items above are delivered and proven.
