# Hull catalogue: Build crafts the parts, Place places

- STATUS: CLOSED
- PRIORITY: 100
- TAGS: v0.19.0

## User facts
- Owner, 2026-12-01, priority: the Hull catalogue crafts with the SHARED
  Inventory crafting planner and presentation semantics. Reuse the owning
  interface. No second craft queue, no catalogue-local queue or progress.
- Section recipe rows show the needed count (x1, x2), NO have count, red
  when the required amount is unavailable.
- A RAW preview as in Inventory: what is missing, the underlying component
  crafts, and what will queue. User wording: RAW is required, explicit.
- BUILD (the existing "Build" the owner names) makes the required components
  through the existing Inventory craft queue ONLY, never the section item.
- PLACE is a separate click: it consumes the section recipe through the
  existing placement owner. No auto-place. Keep the existing placement
  guards (build mode, unlock, range, normal state).
- BUILD and PLACE adjacent, near the visible recipe; PLACE clearly labeled.
- Ready: Build disabled or the existing craft UI; never queue or invent free
  items. Craftable: queue the actual missing components, correct quantity,
  from the shared planner, already-held excluded, no overproduction, double
  click safe, atomic revalidation of capacity, credits and resources.
  Not craftable: RAW missing preview and refusal by existing semantics.
- Legend bottom-left terse (In hold etc.); explanation in tooltips only.
- Head "PARTS 9": remove the irrelevant 9.
- No save format change, no silent recipe fallback, no new permanent tests
  without approval. Existing named tests may be extended.
- Do not edit production-worker files (ships, stations, production views,
  station ledger) without coordination. Do not touch station_switch_sandbox.

## Agent findings (source audit at 8edac0709, nothing run)
- Catalogue: `crates/nova_interface/src/hull/catalogue.rs`. `part_row`
  (:188) prices by `plan_recipe_payment` (hold first, station hold bought).
  Build card (:793) is a `recipe_card` with `need N have M`. Place (:846)
  sets `HeldPart` and returns to Sections; ghost placement pays.
- "9" is `ListView::count`, the shown row count (:615).
- Legend: `spawn_source_legend` (:426), chip plus meaning text.
- Planner: `crates/nova_gameplay/src/crafting.rs` `plan_craft` (:927),
  `plan_craft_short` (:957), `plan_chain` (:984) plans ONE asked recipe.
  `CraftPlanner::step` already composes; several asks need one planner run.
- Queue: `ShipCraftQueue::push` (`crates/nova_ship/src/sections/craft_job.rs:127`)
  accepts several top steps. No save change needed.
- Craft apply: `crates/nova_interface/src/craft.rs` `apply_craft_start_commands`
  (:1922) re-plans live, one Make a pass. Raw view: `card_view` (:820),
  `spawn_steps_and_raw` (:1467), private to the craft module.
- Every section part (frame, panel, ...) has one item recipe
  (`crates/nova_authoring/src/base_content/recipes.rs`).
- Kit: `RecipeNeed::have: Option<u32>` (`crates/nova_ui/src/widget/recipe.rs:59`);
  a count tile (`None`) is never short, so `xN` in red needs a kit change.
- Risk: Place pays from ship hold + station hold; the craft planner's own
  stocks also hold Storage and fleet holds. The shortfall rule must use
  Place's sources or Build and Place disagree.

## Sub-scope: Hull summary cleanup (owner approved, 2026-12-01)
User facts:
- Remove the In progress numeric counter. With 0 jobs hide the WHOLE block,
  head included, with no empty gap; it shows when a job begins and hides
  after the last one completes or is cancelled.
- Remove zero summaries (Damaged 0, Missing 0). Nonzero counts and the
  Missing table stay.
- Keep the Work column. The heading In progress stays, with no count.
- The PARTS 9 counter removal applies.

Agent findings:
- Work: `repair_job_work` (`crates/nova_interface/src/hull/repair_jobs.rs:62`)
  maps `RepairWorkType::Plates` to Repair and `FieldRebuild` to Rebuild, so
  In progress lists both kinds of job.

Delivery (source only, not compiled; cargo gate not held):
- `hull/repair_jobs.rs`: block spawns hidden; `update_hull_repair_jobs`
  sets `Display::None` with no job and `Flex` with one; head has no count.
- `hull/panel.rs`: Damaged and Missing summary rows only above zero.
- `hull/catalogue.rs`: head drops `ListView::count`.
- Docs: `web/src/wiki/interface.md:168`; CHANGELOG Hull page entry collapsed.
- rustfmt --check on the three files: clean.

Verification still owed (on the cargo gate):
- `nova_interface` check, then the existing `hull_page_sandbox` example on
  Xvfb: zero state hides In progress, Damaged and Missing; a Repair and a
  field Rebuild row show; the block hides after the last completes and after
  Cancel. Frames at 1280x720 scale 1.5 and 1920x1080 scale 1.0.

## Sub-scope: Catalogue detail layout and part preview (owner, 2026-12-01)
User facts:
- Detail order: the section name and type first, then the 3D preview.
- Keep Size, Mass, Armor, Sockets. Armor is HP; keep the word Armor; no
  health mechanics rename.
- Inspect the preview: right-mouse drag orbit only while the pointer is over
  the preview or the drag is captured; wheel zoom optional, within existing
  limits. No fullscreen modal this slice.
- Sockets only from real `LinkPoint` geometry with existing render helpers.
  No invented points, no new socket semantics.
- Input consumed by the preview, never flight, RCS, weapons, text or global
  UI right-click. UI close, view change, focus or window loss cancel the
  drag. No global cursor lock, no stale input, no binding leak.
- A new render pass, shader or expensive graph needs approval first.
- The pen icon belongs to the ship or station name header only, never the
  section title.

Agent findings:
- Preview: `manage_hull_part_preview` (`hull/catalogue.rs`), scene from
  `nova_hud::spawn_hull_preview_scene` (`crates/nova_hud/src/preview/hull.rs:147`),
  RTT camera on layer 24, auto spin `turn_hull_previews` (:260) by real time.
- Orbit precedent: `hull_input` (`hull/scene.rs:850`) drains pointer motion
  and wheel every frame via `active_pointer`, acts only in Sections view;
  `OrbitGesture::read_ship` = right button drag; `apply_ship`, `zoom_radius`
  with `SHIP_RADIUS_MIN/MAX`.
- The detail panel scrolls on the wheel (`HullScrollMarker`), and the
  preview sits inside it: a wheel zoom would fight the scroll.
- Bevy 0.20 releases keys on focus loss (`KeyboardFocusLost`) but not mouse
  buttons, so a capture must end on `WindowFocused(false)` itself.
- Socket drawing exists only in the editor: `draw_link_points`
  (`crates/nova_editor/src/placement.rs:1373`) with `Gizmos<EditorGizmos>`.
  `nova_interface` does not depend on `nova_editor`. Gizmos need no new pass
  or shader, but the preview needs its own gizmo group on layer 24.

Decisions (owner, 2026-12-01):
- P1 approved: right drag over the preview orbits it; explicit preview
  ownership of the right button; Sections orbit suppressed while owned;
  focus loss and release end it; no cursor lock. Orbit belongs to the
  preview and resets when the pick changes; auto turn runs until the first
  drag, then the part keeps the player's angle.
- P2 approved: no wheel zoom this slice; the detail scroll keeps the wheel.
- P3 approved: reuse the shared socket helper. `draw_socket` already lives
  in `nova_ship` (`crates/nova_ship/src/gallery/scene.rs:448`), used by the
  editor and the Parts gallery, so nothing moves. No new pass or shader.

Delivery (source only, not compiled):
- Detail head moved above the preview in `spawn_part_detail`.
- `HullPartPreview` gains the shown part entity and a private
  `PartDragType` (Idle, Turning, Spent); `owns_pointer`.
- `drag_hull_part_preview`: starts on a right press over the preview
  (`Hovered`), orbits the preview camera by `OrbitGesture::apply_ship`,
  removes `HullPreviewTurntable` from that scene's turntable at the first
  drag; ends on release or `WindowFocused(false)`; view, pane or pick change
  makes it Spent until release.
- `hull_input` returns while the preview owns the button.
- `NovaOsAppInput::mouse_just_pressed`.
- `HullPartGizmos` group on layer 24, line width 1, gated on `GizmoPlugin`;
  `draw_hull_part_sockets` draws each `LinkPoint` with `draw_socket`.
- rustfmt clean on the edited leaf files.
- Risk, unverified: gizmos drawn in `Update` while the interface holds the
  virtual clock; the gallery precedent runs in the menu.

## Decisions
Pending owner approval of the proposal in the session report.

## Verification
- Planner: several asks plan in one run with no double count (unit test,
  needs approval).
- Catalogue: extend the existing `part_row` tests.
- Live: real input in an AppBuilder fixture on Xvfb, frames at 1280x720
  scale 1.5 and 1920x1080 scale 1.0. Cargo/GPU gate: not held yet.

## Done when
- Build queues only the missing components in the Inventory queue; a double
  click queues nothing more; Place stays a separate click; frames judged.

## Closure (2026-12-02)
- Owner approved the current Catalogue changes on 2026-12-02, as recorded
  in `/tmp/nova-ui-proof.html`. Main had closed #223 and #224 on these frames.
- Retained proof: `/tmp/claude-1000/nova-204/proof-summary.md`,
  `fixture-run/run.log` and `fixture-run/frames/` (F1-F6, F5b; F4 is Parts
  queued after one Queue missing parts).
- Limits: a disposable ore fixture, not a player path. No driven double
  press: the second-press guard (`build.wants()` in
  `apply_craft_start_commands`, `craft.rs`) is proved by code read only.
