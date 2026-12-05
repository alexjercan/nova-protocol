# Text fields type only fresh keys; rename in the detail header

- STATUS: CLOSED
- PRIORITY: 100
- TAGS: v0.19.0

## User facts
- Owner, 2026-12-01: keys pressed while the UI is open, then a later click
  on the Name text box, MUST NOT insert retroactively. Reproduced on
  HullName; audit the shared text box input owner, focus lifetime, and
  queued, stale or unread events. Only fresh keys while focused type.
- Do not just clear every input each frame. Do not drop a valid same-frame
  click plus typing. Preserve compositor, IME, paste, repeat and UTF-8 where
  they exist.
- Reproduce first with a disposable fixture or artifact. Claims stay a
  hypothesis until observed at runtime.
- Follow-up, same day (approved UX): Name editing moves to the TOP of the
  detail page, in the existing name header: the name with a pen/edit icon
  beside it, inline editing in the header. Remove the separate text box and
  Rename form. Keep the rename validation, command owner, limits and
  identity. Enter commits, Escape cancels, focus by the existing inline
  editing convention. Use an existing asset-loaded pen icon if there is one;
  never an emoji. Accessible button name Rename, tooltip, device-aware input
  display, central feedback, no per-button sound. The header shows pending
  edit and error concisely by existing validation; no save per keystroke.
- The input leak MUST be retested after the header change.
- No unrelated rename-everything system.

## Agent findings (source audit at 8edac0709, nothing run)
- `text_field_keyboard` (`crates/nova_ui/src/widget/text_field.rs:451`)
  returns before `keyboard.read()` while no field is focused, and runs under
  `run_if(owns_or_enters(Insert))` (`widget/mod.rs:261`). Its reader cursor
  stays behind while unfocused or gated.
- The interface holds `Time<Virtual>` (`crates/nova_interface/src/pane.rs:1635`).
  Bevy 0.20 swaps message buffers only after a fixed step
  (`bevy_time` `signal_message_update_system` in FixedPostUpdate,
  `bevy_ecs` `message_update_condition`). With the pane open no fixed step
  runs, so every key since the pane opened stays readable.
- Hypothesis: the first focused run reads them all into the field.
- Precedent: `open_command_shell` (`crates/nova_menu/src/pause.rs:168`)
  documents the same trap and reads every frame; `gallery_keyboard`
  (`crates/nova_ship/src/gallery/input.rs:52`) drains while closed.
- The field handles `KeyboardInput` only: no `Ime` and no clipboard paste
  exist today. Repeat (`Pressed` with `repeat`) and UTF-8 boundaries do.
- No pen glyph in `assets/fonts/SGr-IosevkaTerm-Medium.ttf` (U+270D-2712,
  U+1F589-1F58D checked) and no pen icon asset; interface icons are
  code-drawn masks (`crates/nova_interface/src/icons.rs`).
- Name form: `crates/nova_interface/src/rename.rs` `spawn_rename`, used by
  Ships detail, Stations detail (production-worker files, dirty) and the
  Hull summary (`hull/panel.rs:362`). Header: `nova_ui` `detail_head`.

## Sub-scope: Ships detail header (owner, 2026-12-01)

### User facts
- The Ships detail header takes the same inline Rename at the TOP.
- Three stable zones: hull NAME left (bounded, ellipsis, pen), the actual
  assigned or home station NAME in the middle (does not shift with name
  length), STATUS at the right edge. Flex or grid reserved tracks with
  min-width 0; no monospace glyph-count assumption. Responsive fallback to
  read-only rows; stable at different name lengths.
- The owner reads two header chips as "own station" and "old station":
  ambiguous. Show the real station name, never "Owned station" as a name,
  never a rename of the station. Ownership semantics go in an accessible
  tooltip if not in the primary header. Current station and assignment
  home must be labelled accurately; no invented present station while the
  ship travels.
- Station identity names persist through Switch and save; this is
  presentation only unless a real rename bug is reproduced.
- Every Ships state variant (owned, station worker, fleet, offers, parked
  slots, known non-station states) shows a meaningful blank for a defined
  absence, never "None" noise.
- File handoff: production owns `ships/mod.rs`, `view.rs`, `detail.rs`
  until its checks release them. Do not edit Ships yet. A shared header API
  and the Hull header are fine. Later only the header, not Mine draft or
  deal code.

### Agent findings (source audit, dirty tree on 8edac0709, nothing run)
- Header today: `detail_head(&row.name, "")` plus tags, per row kind
  (`crates/nova_interface/src/ships/detail.rs:139-172`):
  - Worker: `row.station` tag (Nav), `Hired` tag if hired, state chip.
    `row.station` is the books (home) station from the ledger
    (`view.rs:941-944`, `:972`), not where the ship is now.
  - Fleet, hired: `Hired` tag, state chip. No station.
  - Fleet own and Parked: `row.station` owned -> name tag Nav; not owned ->
    name tag TextSecondary; `None` -> literal "No station" tag. Fleet rows
    always set `station: None` (`view.rs:1291`), so every own fleet ship
    reads "No station".
  - Parked: `row.station` is the station it is PARKED AT
    (`view.rs:1330`, frozen `:1367`), a current place, owned or not.
  - Hire offer: job word tag, offering (docked) station tag TextSecondary
    (`view.rs:1406-1424`).
- Hypothesis (not observed at runtime): the "own station" and "old
  station" chips are the same name tag in Nav vs TextSecondary colour, so
  colour alone carries "owned", and the tag means home for a worker but
  parked-at for a parked hull.
- Fake fallbacks in the name source (`view.rs`, production-owned):
  `station_name` and `live_station_tag` write "Station" for a live station
  with no `Name` (`:773`, `:781`); `station_id_name` falls back to the raw
  id (`:813`); a frozen parked station name falls back to "" (`:1360`).
- Switch: `deals/switch.rs` and the Switch command path write no `Name`
  (search only; not observed at runtime).
- Station Name audit (started, not done): a frozen body keeps
  `Option<Name>` (`crates/nova_world/src/frozen.rs:539`, freeze at `:945`),
  so the frozen type allows a nameless station. Whether every station spawn
  path, load and lint require a Name is not yet traced.

### Proposal (sent to main; needs the production file release)
- Shared header in `rename.rs` (Hull first): name track `1fr`, min-width 0,
  ellipsis, pen; middle track for one station name; right track for
  status. Reserved tracks, so the middle and right stay put.
- Ships hunk: replace `detail.rs:139-172` (the `detail_head` block in
  `spawn_detail`) and drop the `spawn_rename` call in `spawn_hull_verbs`
  (`detail.rs:100-102`). Middle per kind: Worker -> home station name,
  tooltip "Home station" plus ownership; Parked -> parked-at station name,
  tooltip "Parked at" plus owned or not; Hire -> offering station, tooltip
  "Offered by"; Fleet -> blank (follows the player). Right: state chip,
  and `Hired` or the job word beside it.

## Decisions
- Main, 2026-12-01: T1 code fix, R1-R3 approved (see session report);
  permanent T1 test not yet approved.
- Main, 2026-12-01: Ships header hunks (`detail.rs:139-172`, delete
  `detail.rs:100-102`) approved ONLY after the production handoff. Fleet
  middle blank is a true absence. Right zone keeps a minimal status; never
  the same word twice.
- Main, 2026-12-01: do NOT blank the four `view.rs` fallbacks. A missing
  required station Name or unknown id is not a defined absence. Keep the
  existing resolution; header only. Audit separately which valid runtime
  conditions reach the "Station" / raw id / empty fallbacks, and whether
  freeze, load or lint requires a station Name; report a minimal strict fix
  (fail loud at load, not a UI panic) if invalid. No production view hunks
  authorized now.

- Main, 2026-12-01: `rename_title(target, current, place) -> impl Bundle`
  approved. It has no fixed layout; each pane places it. Shared
  `icon_image_button` is public in `nova_ui`. A press elsewhere while
  editing only commits (a catcher covers the window). Enter on an invalid
  name keeps the caret. Escape or an invalid blur restores the name.
- Main, 2026-12-01: production released the Ships head hunks. The Ships
  head is three grid tracks (title, station with hover hint, status). The
  Stations worker moved Stations to `rename_title` and deleted the Name
  block.
- Queued: a full-name hover tooltip on the title; wiki `interface.md`
  "Naming a ship or station" prose.
- Main, 2026-12-01: startup panic fixed. Cycle: `UiThemeSystems` ->
  `TextFieldSystems` -> `finish_rename_titles` -> `apply_hull_renames` ->
  `HullPaneSystems` -> `UiThemeSystems`. `finish_rename_titles` now runs
  only `.after(TextFieldSystems)`; its rename applies next frame. Boot
  proof: logs in `/tmp/claude-1000/rename-boot/{before,after}/run.log`.
  Still to prove at runtime: Enter and blur with the next-frame apply; no
  title rebuild overwrites the shown name; no duplicate command.

## Verification
- Disposable repro first: key, unfocused update, focus, update; the field
  gains the stale key (expected before the fix).
- Regression proof for the reproduced failure: needs owner approval; not
  added. Proposed, in `crates/nova_ui/src/widget/tests/`:
  `a_key_pressed_before_the_click_never_types` (a key on an earlier frame,
  and a key before the press in the same frame) and
  `a_click_then_typing_in_one_frame_types`. Before and after evidence:
  `/tmp/claude-1000/t1-repro/`.
- Live: AppBuilder fixture, real keys and clicks on Xvfb, before and after
  the header change.
- Disposable T1 repro (2026-12-01, removed after): real pointer press and
  key messages, `Time<Virtual>` paused. Before the fix, a key on an earlier
  frame and a key before the press in the same frame typed `q`. After the
  fix, all 4 cases pass: both stale keys dropped, a press then `ab` in one
  frame types `ab`, a later key types. Log: `/tmp/claude-1000/t1-repro/`.
- Rename runtime (private Xvfb, lavapipe, sandboxed XDG): Enter, Escape,
  invalid Enter and a press elsewhere each pass with real keys. One
  `HullRenameCommand` per commit, the title never shows an old name after a
  commit, the press under the catcher fires nothing.
- Found at runtime and fixed: `finish_rename_titles` read Enter from
  `ButtonInput<Key>`, which a key written after the input systems reaches
  one frame late, so a driven invalid Enter dropped the caret. It now reads
  the same `KeyboardInput` messages as the field.

## Done when
- A key typed before focus never reaches a field; same-frame click and
  typing still types; rename lives in the header; rechecked after it.

## Closure (2026-12-02)
- Owner approved the current rename and text-field changes on 2026-12-02,
  as recorded in `/tmp/nova-ui-proof.html`. On reading this file, the owner
  accepts the recorded live check (Verification: before and after the
  header change), the four stale-key cases and the rename runtime results
  as the retest.
- Retained evidence: the notes above and the code: stale keys skipped in
  `crates/nova_ui/src/widget/text_field.rs:553-569`; `rename_title` in the
  Hull (`hull/panel.rs:392`), Ships (`ships/detail.rs:232`) and Stations
  (`stations/detail.rs:253`) heads.
- Limits: the raw artifacts are deleted (`/tmp/claude-1000/t1-repro/`,
  `/tmp/claude-1000/rename-boot/`), and no frame shows the pen editor or
  fresh-key typing. The T1 regression test is not added (not approved).
  IME and paste do not exist in the field.
