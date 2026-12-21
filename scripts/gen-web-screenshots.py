#!/usr/bin/env python3
"""Package the game's captured screenshots (and generate the section icons) into
the web site's asset folder.

The web site (`web/src/assets/`) references a set of screenshots that the capture
examples produce and a handful of tiny section icons. This script is the "move
the right files, at the right size, to the right place" step at the end of the
capture pipeline:

  1. It VALIDATES and COPIES each captured screenshot from a staging dir into
     `web/src/assets/`. Figures/heroes are 16:9 and copied as-is (the site sizes
     them with `aspect-ratio: 16/9; object-fit: cover`); thumbnails are 16:9 too.
     A file that is present but the wrong shape is a hard error - a silent bad
     asset is worse than a missing one. A shot not captured yet is reported and
     skipped, so this is safe to run before every shot exists.
  2. It BUILDS the composite shots a single capture cannot make (the devlog-5
     stance comparison) by decoding two already-copied figures with a tiny
     stdlib PNG codec, contain-scaling each into half the frame, and writing the
     side-by-side result. A distinct capture staged for the composite name wins.
  3. It GENERATES the six 44x44 section icons directly (simple flat diagram
     glyphs, matching the editor's per-section colours) - these are authored, not
     captured.

`--report` prints the ADVISORY coverage worklist and exits 0: it scans
`web/src/**` for referenced `assets/<name>` images, diffs them against the
manifest below and the shipped `web/src/assets/`, and prints every gap with its
owner class - `capturable` (a game render some example can produce), `manual`
(authored art: post cards, icons, diagrams) or `historical` (a figure for an
older shipped version, at best approximated by the current build). It runs no
capture and NEVER fails: a missing image is a worklist item, not a broken build.
It closes with the GAME's half of the same worklist: every Scenarios-picker
thumbnail still on generated placeholder art (`manual` - real scenario art is
authored, not captured), read from `scripts/gen-scenario-thumbnails.py`.

`--self-test` round-trips synthetic images through the PNG codec (all five row
filters, RGB + RGBA) and exits, so the decode/resize/compose path is checkable
without any GPU-captured asset.

Capturing the screenshots (needs a display + a GPU; use Xvfb + lavapipe headless)
into the staging dir, then packaging them:

    scripts/capture-web-shots.sh                  # every producer, then package
    scripts/capture-web-shots.sh screenshot_orbit # or just the one being worked on

The site shows MAINLINE, from a clean install, so that driver sandboxes
NOVA_MODDING_CACHE_ROOT and NOVA_CONFIG_ROOT under target/capture-home and
re-stamps the enabled-mod set to base-only before each producer. Without that
the run reads the developer's own directories - the data directory's installed
mods merge live at load and reskin the fleet - and, worse, inherits whatever the
LAST producer saved: `screenshot_scenario_picker` enables the example mod on
purpose, whose hull override then dressed every shot taken after it.
`scripts/capture-web-media.sh` does the same for the loops.

Run from the repo root. Uses only the Python standard library (no Pillow), like
`scripts/gen-placeholder-sounds.py`, so it needs no third-party package: PNG
dimensions are read from the IHDR header, and a tiny built-in PNG codec
(zlib-backed) both decodes the figures the composites need and encodes the icons
and composites.
"""

import argparse
import importlib.util
import os
import re
import shutil
import struct
import sys
import zlib

REPO_ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DEFAULT_STAGE = os.path.join(REPO_ROOT, "target", "shots")
WEB_SRC = os.path.join(REPO_ROOT, "web", "src")
WEB_ASSETS = os.path.join(REPO_ROOT, "web", "src", "assets")

# A shipped news figure is FROZEN. The living assets - the wiki pages, the
# landing page, the part catalog - document what the game does now, and are
# meant to be re-captured every cycle. A news figure documents what one release
# changed, so re-capturing it replaces the evidence with footage of a game that
# post was never about: v0.11.0's collider figures came back showing the
# v0.12.0 editor.
#
# The rule is the NAME. Anything in the `news-` namespace is frozen once it
# exists under web/src/assets, which is also the moment it ships. While a post
# is still being authored its own prefix has to stay open, so NOVA_UNFREEZE
# takes a comma-separated prefix list: `NOVA_UNFREEZE=news-0120`.
FROZEN_NAMESPACE = ("news-", "thumb-news-")
UNFROZEN_PREFIXES = [
    prefix for prefix in os.environ.get("NOVA_UNFREEZE", "").split(",") if prefix
]


def frozen(name):
    """Whether writing `name` would overwrite a figure a post already ships."""
    if not name.startswith(FROZEN_NAMESPACE):
        return False
    if any(name.startswith(prefix) for prefix in UNFROZEN_PREFIXES):
        return False
    return os.path.exists(os.path.join(WEB_ASSETS, name))

# Every screenshot the site references, grouped by kind. `stage` is the filename
# the capture examples write; `web` is the destination name (identical here).
# 16:9 figures and thumbnails are copied as-is (the site sizes them). The example
# that produces each is noted so it is obvious what to run.
#
# Shots not yet produced by an example are listed with example=None: the script
# reports them as pending and skips them, so it stays useful as coverage grows.
FIGURES = [
    # name                              example
    # The Drydock drift beauty shots.
    ("wiki-sections.png",               "screenshot_hero_ship"),
    # A hull coming apart: the outer sections blowing off a core still firing.
    ("wiki-ships-damage.png",           "loop_damage_sequence"),
    # The part-candidate viewer shows the seven body meshes before functional
    # modules are mounted by content. v0.10.0 evidence and nothing else: those
    # craft left base for The Ledger, so this figure is HISTORICAL and is not
    # re-captured - the news index card and `news-0100-racer-exploded.png` are
    # its only readers.
    ("parts-viewer-racer-exploded.png", None),
    ("tutorial-menu.png",               "screenshot_menu"),
    # The other menu states: the Settings panel over the menu, its Controls
    # tab, and the Scenarios picker with a campaign's chapters indented under
    # its header.
    ("wiki-settings.png",               "screenshot_menu"),
    ("wiki-controls.png",               "screenshot_menu"),
    ("wiki-scenarios-picker.png",       "screenshot_scenario_picker"),
    ("wiki-first-scenario-picker.png",  "screenshot_scenario_picker"),
    # The Rock hollow combat set, one producer per beat.
    ("tutorial-radar-lock.png",         "screenshot_radar_lock"),
    ("wiki-radar.png",                  "screenshot_radar_lock"),
    ("news-090-contextual-hud.png",     "screenshot_contextual_hud"),
    ("feature-combat.png",              "screenshot_combat_lock"),
    ("tutorial-combat-lock.png",        "screenshot_combat_lock"),
    ("wiki-hud.png",                    "screenshot_combat_hud"),
    # The focused shell figure under Flight readouts: the velocity and gravity
    # spheres enclosing the fleet's biggest hull, which a fixed-radius shell
    # could not do.
    ("wiki-hud-shell.png",              "screenshot_hud_shell"),
    ("wiki-combat.png",                 "screenshot_combat_wide"),
    ("news-090-combat-readability.png", "screenshot_combat_wide"),
    # The ordnance pair the combat wiki page carries under Torpedoes and
    # Damage types: the salvo in flight, and what the blast left.
    ("wiki-combat-torpedo.png",         "screenshot_torpedo_run"),
    ("wiki-combat-aftermath.png",       "screenshot_torpedo_run"),
    # The flight-computer set: the held ring, the departure burn, the flip.
    ("tutorial-orbit.png",              "screenshot_orbit"),
    ("feature-autopilot.png",           "screenshot_goto_burn"),
    ("wiki-flight.png",                 "screenshot_flip_burn"),
    # The section closeups: the parts that fly a ship, then the ones that
    # fight with it.
    ("wiki-section-controller.png",     "screenshot_section_frame"),
    ("wiki-section-hull.png",           "screenshot_section_frame"),
    ("wiki-section-hull-cargo.png",     "screenshot_section_frame"),
    ("wiki-section-hull-tank.png",      "screenshot_section_frame"),
    ("wiki-section-thruster.png",       "screenshot_section_frame"),
    ("wiki-section-turret.png",         "screenshot_section_weapons"),
    ("wiki-section-turret-twin.png",    "screenshot_section_weapons"),
    ("wiki-section-torpedo-bay.png",    "screenshot_section_weapons"),
    # The lance, on a gunboat built around one: the bore charging, the sight
    # line across the gap, the wide shot mid-flight, and the corridor it
    # leaves. The siege lance rides the same range on its own bench.
    ("wiki-section-railgun.png",          "screenshot_railgun"),
    ("wiki-section-railgun-sight.png",    "screenshot_railgun"),
    ("wiki-section-railgun-corridor.png", "screenshot_railgun"),
    ("wiki-combat-railgun.png",           "screenshot_railgun"),
    ("catalog-siege-railgun-lance-section.png", "screenshot_railgun"),
    # The ship-section verbs: the clamp with both sleeves out, the bow
    # emitter's beam on a locked rock and the crater it leaves, and the
    # dorsal intake under the canister it is about to take.
    ("wiki-section-docking.png",          "lesson_dock_envelope"),
    ("wiki-section-mining-beam.png",      "screenshot_mining_beam"),
    ("wiki-section-mining-beam-carve.png", "screenshot_mining_beam"),
    ("wiki-section-cargo-intake.png",     "mine_and_sell"),
    # The drive family on one bench: the size comparison, then each large
    # drive on its own.
    ("wiki-section-drives.png",         "screenshot_section_drives"),
    ("wiki-section-vector-drive.png",   "screenshot_section_drives"),
    ("wiki-section-capital-drive.png",  "screenshot_section_drives"),
    # The command shell, and the TAB interface's map and ship panes.
    ("wiki-command-shell.png",          "screenshot_command_shell"),
    ("wiki-interface-map.png",          "screenshot_interface"),
    ("wiki-interface-ship.png",         "screenshot_interface"),
    ("wiki-interface-inventory.png",    "screenshot_interface"),
    # Current editor, sandbox and release diagnostics.
    ("feature-editor.png",               "screenshot_editor"),
    ("wiki-sandbox-range.png",           "screenshot_editor"),
    ("news-0110-collider-before.png",    "screenshot_editor"),
    ("news-0110-collider-after.png",     "screenshot_editor"),
    # The script half of the document, authored in EVENTS mode: a handler with
    # its filters and action, and an expression opened as a page of rows.
    ("feature-editor-events.png",        "screenshot_editor"),
    ("news-0110-damage-levels.png",      "screenshot_damage_levels"),
    # The comms stack with one card per channel, over the ship's shoulder.
    ("news-0130-comms-channels.png",     "screenshot_comms"),
    # The editor's Generate block with a landed hull, and its Save As window.
    ("news-0130-hull-plan.png",          "loop_hull_generate"),
    ("news-0130-editor-save-as.png",     "loop_hull_generate"),
    # Frozen v0.14.0 figures are authored by dedicated pinned Content Machine
    # binaries. They enter this packager through --stage-dir, not Cargo examples
    # in this repository.
    ("news-0140-docking-port.png",       None),
    ("news-0140-season-one-comms.png",   None),
    ("news-0140-handbook-progress.png",  None),
    ("news-0140-industrial-hulls.png",   None),
    ("news-0140-hull-scale-hud.png",     None),
    # The v0.15.0 post: the New Game seed window, one generated ship per role
    # beside a wreck, a drafted plate repair, and a docked Sell.
    ("news-0150-world-setup.png",        "screenshot_menu"),
    ("news-0150-generated-ships.png",    "screenshot_generated_ships"),
    ("news-0150-ship-repair.png",        "screenshot_ship_repair"),
    ("news-0150-inventory-trade.png",    "trade_loop"),
    # v0.16.0 release figures use pinned news-specific producers.
    ("news-0160-start-hulls.png",        "news_0160_start_hulls"),
    ("news-0160-station-pane.png",       "news_0160_station_pane"),
    ("news-0160-jobs-pane.png",          "news_0160_jobs_pane"),
    ("news-0160-market-inspector.png",   "news_0160_market_inspector"),
    ("news-0160-load-screen.png",        "news_0160_load_screen"),
    ("news-0160-settings-presets.png",   "news_0160_settings_presets"),
    ("news-0160-station-archetypes.png", "news_0160_station_archetypes"),
    ("news-0160-generated-scale.png",   "news_0160_generated_scale"),
    ("greeble-catalog.png",              "greeble_catalog"),
    # One ROW of that wall, read close enough that a piece's id, its box in
    # meters and its health are legible. The whole wall is a picture of how
    # many there are; a row is a picture of what one IS.
    ("greeble-catalog-industrial.png",   "greeble_catalog"),
]

# Thumbnails are 16:9 too (the post cards size them at 300px wide).
THUMBNAILS = [
    ("thumb-news-0.11.0.png", "wfc_arena"),
    # Dedicated pinned Content Machine capture; supplied through --stage-dir.
    ("thumb-news-0.14.0.png", None),
    # A frame of the news-0150-release-lead loop, cut into the stage by
    # scripts/capture-web-media.sh (`STILL_CUTS`); run that script first.
    ("thumb-news-0.15.0.png", None),
    # Cut from the inspected release-lead GOTO frame by capture-web-media.sh.
    ("thumb-news-0.16.0.png", None),
    # The same window of the docked trader as news-0170-trader-docked.png;
    # a CUTS row writes it.
    ("thumb-news-0.17.0.png", None),
    # A frame of the news-0180-dock-clamp loop, cut into the stage by
    # scripts/capture-web-media.sh (`STILL_CUTS`); run that script first.
    ("thumb-news-0.18.0.png", None),
    # A frame of the news-0190-switch-station loop, cut into the stage by
    # scripts/capture-web-media.sh (`STILL_CUTS`); run that script first.
    ("thumb-news-0.19.0.png", None),
    ("thumb-devlog-3.png", None),
    ("thumb-devlog-4.png", None),
    ("thumb-devlog-5.png", None),
]

# Composites built in-script from two already-copied figures placed side by side
# (each scaled to half width) into one 16:9 frame - the shots a single capture
# cannot make. (web name, left source web name, right source web name). Like an
# alias, a distinct capture staged for the composite name wins over the build.
# Empty: the devlog-5 stance comparison was built here from two shots, and both
# it and `devlog5-target-viewfinder` were deleted without a replacement - the
# site references neither.
COMPOSITES = [
    (
        "news-0110-collider-before-after.png",
        "news-0110-collider-before.png",
        "news-0110-collider-after.png",
    ),
]

# Three tall crops in one 16:9 release figure. Each source carries a horizontal
# focus in source-width fractions so the crop keeps its subject.
TRIPTYCHS = [
    (
        "news-0110-scenarios.png",
        ("wiki-combat-aftermath.png", 0.52),
        ("tutorial-menu.png", 0.45),
        ("wiki-sandbox-range.png", 0.50),
    ),
    # The three same-stat hull builds side by side: personnel, cargo, tank.
    (
        "news-0130-hull-builds.png",
        ("wiki-section-hull.png", 0.50),
        ("wiki-section-hull-cargo.png", 0.50),
        ("wiki-section-hull-tank.png", 0.50),
    ),
]

# Figures cut from a staged bench frame under a news name: `(x, y, w, h)` is a
# 16:9 window in source pixels, written at its own size (the site scales it).
# The research benches stage under their own names and print a readout across
# the top of the frame, the seed line that makes a hand-run reproducible. A
# post figure has no use for that line, so three of the four windows start
# below it. The asteroid grid is the exception: its window is the whole
# 1920x1080 frame, so that figure ships WITH the readout.
#
# The producer column is why this table is a table: `--producers` walks it, so
# a cut source is captured by the sweep like every other name here. The bench
# frame itself gets no FIGURES row - it carries the readout, which is the whole
# reason the post figure is a CUT of it - and without this column nothing would
# ever run the bench again.
#   web name                         stage source                producer             window
CUTS = [
    ("news-0130-asteroid-kinds.png",  "asteroid-kinds-grid.png",  "asteroid_kinds",    (0, 0, 1920, 1080)),
    ("news-0130-planet-types.png",    "planet-types-lineup.png",  "planet_types",      (107, 100, 1706, 960)),
    ("news-0130-hull-row.png",        "wfc-ships-row.png",        "wfc_ships",         (107, 60, 1706, 960)),
    ("news-0130-block-fleet.png",     "first-shift-ships.png",    "first_shift_ships", (120, 230, 1440, 810)),
    # The v0.17.0 post. Each window drops the dev readout, the status line or
    # the empty part of a 1920x1080 editor frame.
    ("news-0170-first-job.png",       "news-0170-first-job.png",      "news_0170_first_job",   (320, 40, 1280, 720)),
    ("news-0170-mod-hub.png",         "editor-mod-new.png",           "editor_mod_project",    (640, 360, 640, 360)),
    ("news-0170-package.png",         "s10-package-modal.png",        "editor_mod_project",    (640, 360, 640, 360)),
    ("news-0170-asset-tiles.png",     "views-1920-section.png",       "editor_views",          (0, 360, 1280, 720)),
    ("news-0170-ship-back.png",       "views-1920-ship.png",          "editor_views",          (0, 0, 1280, 720)),
    ("news-0170-theme-picker.png",    "views-1920-picker.png",        "editor_views",          (335, 195, 960, 540)),
    ("news-0170-events-drag.png",     "editor-blocks-drag.png",       "editor_blocks",         (0, 36, 768, 432)),
    ("news-0170-add-search.png",      "editor-shell-add-search.png",  "editor_shell",          (720, 250, 640, 360)),
    # The v0.18.0 post. Each window is the part of a 1920x1080 walk frame
    # that holds the line, the row or the form the figure is about.
    ("news-0180-key-row.png",         "key-hints-weapons.png",        "screenshot_key_hints",   (460, 432, 1152, 648)),
    ("news-0180-pad-row.png",         "key-hints-pad-weapons.png",    "screenshot_key_hints",   (505, 432, 1152, 648)),
    ("news-0180-contraband.png",      "contraband-trade-refusal.png", "system_contraband_trade", (208, 18, 1504, 846)),
    ("news-0180-station-control.png", "job-recover-control.png",      "system_job_recover",     (0, 360, 1280, 720)),
    ("news-0180-supply.png",          "job-supply-short.png",         "system_job_supply",      (240, 264, 1440, 810)),
    ("news-0180-events-blocks.png",   "events-blocks-jobs.png",       "news_0180_events_blocks", (0, 0, 1280, 720)),
    # The escort raiders of two advancement bands, cut at one size so the two
    # hulls share a scale. The sweep runs the default `--band start`; the core
    # frame is staged by `escort_job_sandbox -- --band core`.
    ("news-0180-escort-bands-start.png", "escort-job-sandbox-start.png", "escort_job_sandbox", (400, 150, 1120, 630)),
    ("news-0180-escort-bands-core.png",  "escort-job-sandbox-core.png",  "escort_job_sandbox", (400, 30, 1120, 630)),
    # The v0.19.0 post. Every window is the whole 1920x1080 frame: a pane
    # figure shows the whole pane, never a strip of it.
    ("news-0190-craft-plan.png", "news-0190-craft-plan.png", "news_0190_craft", (0, 0, 1920, 1080)),
    ("news-0190-craft-queue.png", "news-0190-craft-queue.png", "news_0190_craft", (0, 0, 1920, 1080)),
    ("news-0190-research.png", "research-node.png", "research_sandbox", (0, 0, 1920, 1080)),
    ("news-0190-catalogue.png", "sandbox-catalogue-all.png", "station_docked_sandbox", (0, 0, 1920, 1080)),
    ("news-0190-production.png", "production-head-blocked-phosphor.png", "production_sandbox", (0, 0, 1920, 1080)),
    ("news-0190-buy-station.png", "station-own-sandbox-armed.png", "station_own_sandbox", (0, 0, 1920, 1080)),
    ("news-0190-station-bought.png", "station-own-sandbox-bought.png", "station_own_sandbox", (0, 0, 1920, 1080)),
    ("news-0190-refurbish-quote.png", "news-0190-refurbish-quote.png", "news_0190_refurbish", (0, 0, 1920, 1080)),
    ("news-0190-refurbish-owned.png", "news-0190-refurbish-owned.png", "news_0190_refurbish", (0, 0, 1920, 1080)),
    ("news-0190-stations.png", "stations-owned-game.png", "ships_stations_sandbox", (0, 0, 1920, 1080)),
    ("news-0190-ships.png", "ships-game.png", "ships_stations_sandbox", (0, 0, 1920, 1080)),
    ("news-0190-asteroid-kinds.png", "asteroid-kinds-grid.png", "asteroid_kinds", (0, 0, 1920, 1080)),
    ("news-0190-combat-hud.png", "feature-hud.png", "screenshot_combat_hud", (0, 0, 1920, 1080)),
    # The New Game role step: the 16:9 window round its panel.
    ("news-0190-new-game-roles.png", "menu-role-step.png", "screenshot_menu", (355, 195, 1209, 680)),
    # The planet_types gallery: its header line is the showroom's key
    # legend, so the cuts start below it.
    ("news-0190-planet-types.png", "planet-types-lineup.png", "planet_types", (53, 60, 1813, 1020)),
    ("news-0190-planet-temperate.png", "planet-types-focus-temperate.png", "planet_types", (110, 62, 1700, 956)),
    ("news-0190-gas-giant.png", "news-0190-gas-giant.png", "news_0190_gas_giant", (0, 0, 1920, 1080)),
    ("news-0190-map-picture.png", "mapdetail-planet-phosphor.png", "map_sectors_sandbox", (0, 0, 1920, 1080)),
    ("news-0190-map-goto.png", "mapdetail-farstation-phosphor.png", "map_sectors_sandbox", (0, 0, 1920, 1080)),
    ("news-0190-ships-trade.png", "ships-trader-game.png", "ships_stations_sandbox", (0, 0, 1920, 1080)),
    ("news-0190-ships-for-hire.png", "ships-forhire-game.png", "ships_stations_sandbox", (0, 0, 1920, 1080)),
    ("news-0190-ships-hired.png", "ships-assign-hire-phosphor.png", "ships_stations_sandbox", (0, 0, 1920, 1080)),
    ("news-0190-jobs.png", "sandbox-jobs-starter.png", "job_board_sandbox", (0, 0, 1920, 1080)),
    ("news-0190-field-repair.png", "field-repair-sandbox-pane.png", "field_repair_sandbox", (0, 0, 1920, 1080)),
    ("news-0190-kit-damaged.png", "consumables-sandbox-hull-damaged.png", "consumables_sandbox", (0, 0, 1920, 1080)),
    ("news-0190-kit-use.png", "consumables-sandbox-use.png", "consumables_sandbox", (0, 0, 1920, 1080)),
    ("news-0190-kit-healed.png", "consumables-sandbox-hull-healed.png", "consumables_sandbox", (0, 0, 1920, 1080)),
    ("news-0190-sos.png", "sos-rescue-sandbox-pane.png", "sos_rescue_sandbox", (0, 0, 1920, 1080)),
    ("news-0190-sos-repaired.png", "sos-rescue-sandbox-pane-repaired.png", "sos_rescue_sandbox", (0, 0, 1920, 1080)),
    ("news-0190-sos-docked.png", "sos-rescue-sandbox-docked.png", "sos_rescue_sandbox", (0, 0, 1920, 1080)),
    # The faction_palettes walk ends on one grid: four palettes, one row
    # each, in one scene.
    ("news-0190-palettes.png",        "faction-palette-grid.png", "faction_palettes",     (0, 0, 1920, 1080)),
    # The start_hull_showroom walk ends on one lineup: the six start hulls
    # three over three in one scene.
    ("news-0190-start-hulls.png",     "start-hull-lineup.png",  "start_hull_showroom",  (0, 0, 1920, 1080)),
]

# Composite output frame (16:9, the figure resolution the capture examples use).
COMPOSITE_SIZE = (1920, 1080)

# Wiki mechanic pages that reuse a captured shot of the same subject (no separate
# capture): {web name -> source web name}. The source must be copied first. Swap
# any of these for a distinct capture later by dropping the file in the stage dir
# (it takes precedence - see process_group).
ALIASES = {
    "news-090-scenario-campaigns.png": "wiki-scenarios-picker.png",
    # The v0.12.0 post's figures, frozen under its own namespace. A news figure
    # is evidence for what one release changed, so it takes a copy of the
    # living shot rather than pointing at one that will be re-cut next cycle
    # (see `frozen`). The card is frozen on the same terms, off the same shot.
    "news-0120-editor.png": "feature-editor.png",
    "news-0120-condition-page.png": "feature-editor-events.png",
    "news-0120-range.png": "wiki-sandbox-range.png",
    "news-0120-controls.png": "wiki-controls.png",
    "news-0120-thruster-bell.png": "wiki-section-thruster.png",
    "news-0120-drives.png": "wiki-section-drives.png",
    "thumb-news-0.12.0.png": "feature-editor.png",
    # The v0.13.0 post, on the same terms. The inspector figure reads the
    # editor's living shot until a pose on a placed beacon exists.
    "news-0130-railgun-sight.png": "wiki-section-railgun-sight.png",
    "news-0130-menu-backdrop.png": "tutorial-menu.png",
    "news-0130-volume-sliders.png": "wiki-settings.png",
    "news-0130-editor-meters.png": "feature-editor.png",
    "thumb-news-0.13.0.png": "wiki-section-railgun-sight.png",
    # The v0.10.0 and v0.11.0 posts, retrofitted into their namespaces.
    # Both shipped naming living shots, so a re-cut of the wiki or the
    # landing page silently reillustrated them.
    "news-0100-autopilot.png": "feature-autopilot.png",
    "news-0100-combat.png": "feature-combat.png",
    "news-0100-racer-exploded.png": "parts-viewer-racer-exploded.png",
    "news-0110-greeble-atlas.png": "greeble-catalog.png",
    # Section variants that share geometry intentionally share a product card.
    "catalog-basic-controller-section.png": "wiki-section-controller.png",
    "catalog-basic-thruster-section.png": "wiki-section-thruster.png",
    "catalog-vector-thruster-section.png": "wiki-section-vector-drive.png",
    "catalog-capital-thruster-section.png": "wiki-section-capital-drive.png",
    "catalog-light-hull-section.png": "wiki-section-hull.png",
    "catalog-reinforced-hull-section.png": "wiki-section-hull.png",
    "catalog-cargo-hull-section.png": "wiki-section-hull-cargo.png",
    "catalog-tank-hull-section.png": "wiki-section-hull-tank.png",
    "catalog-torpedo-section.png": "wiki-section-torpedo-bay.png",
    "catalog-heavy-torpedo-section.png": "wiki-section-torpedo-bay.png",
    "catalog-lance-torpedo-section.png": "wiki-section-torpedo-bay.png",
    "catalog-pdc-kinetic-turret-section.png": "wiki-section-turret.png",
    "catalog-pdc-pierce-turret-section.png": "wiki-section-turret.png",
    "catalog-pdc-twin-kinetic-turret-section.png": "wiki-section-turret-twin.png",
    "catalog-pdc-twin-pierce-turret-section.png": "wiki-section-turret-twin.png",
    "catalog-railgun-lance-section.png": "wiki-section-railgun.png",
    "catalog-mining-beam-section.png": "wiki-section-mining-beam.png",
    "catalog-cargo-intake-section.png": "wiki-section-cargo-intake.png",
    # The gravity chapter asks for a well it can read: a body on black is a
    # rock, and the only frame in the set that SHOWS a well is the orbit shot -
    # the planetoid, the holo ring across it, the radius spoke and the ship on
    # the far end of that spoke. No producer in this set tries.
    "wiki-gravity.png": "tutorial-orbit.png",
}

# A `news-` still is a LEAF: an alias may write one, nothing may read one. A
# news figure is frozen (see `frozen`), so a living shot that aliased it would
# inherit a freeze it never asked for and quietly stop tracking the game.
# web/tests/assets.test.js holds the same rule on the page side.
_borrowed = sorted(
    name for name, source in ALIASES.items() if source.startswith("news-")
)
if _borrowed:
    raise SystemExit(
        "alias sources a frozen news figure, point it at the living shot: "
        + ", ".join(f"{name} <- {ALIASES[name]}" for name in _borrowed)
    )

# 44x44 authored section icons: (web name, section letter, RGB accent). Colours
# echo the editor's component cards.
ICONS = [
    ("icon-hull.png",        "hull",        (0x5B, 0x8F, 0xB9)),
    ("icon-controller.png",  "controller",  (0x4F, 0xB7, 0xB3)),
    ("icon-thruster.png",    "thruster",    (0xD1, 0x8A, 0x3E)),
    ("icon-turret.png",      "turret",      (0xC8, 0x55, 0x55)),
    ("icon-torpedo-bay.png", "torpedo-bay", (0x8E, 0x6F, 0xC0)),
    ("icon-railgun.png",     "railgun",     (0x7A, 0xA6, 0xD6)),
    ("icon-docking.png",     "docking",     (0x87, 0x93, 0xA1)),
]

ICON_SIZE = 44
FIGURE_ASPECT = 16.0 / 9.0
ASPECT_TOLERANCE = 0.02

# --- coverage report (`--report`, advisory) -----------------------------------

# Owner classes, in report sort order. `capturable` names a game render some
# cataloged example can capture; `manual` is authored art no
# automation can produce; `historical` illustrates an older shipped version, so
# the current build can only approximate it.
OWNERS = ("capturable", "manual", "historical")

# Site files that may reference an asset, and the reference form they use.
SCAN_SUFFIXES = (".html", ".md", ".css", ".js")
ASSET_REF = re.compile(r"assets/([A-Za-z0-9._-]+\.(?:png|jpg|jpeg|gif|svg|webp))")

# Owner class for a reference the manifest does not declare: first matching
# prefix wins. Game-rendered surfaces are capturable even without a producer
# slot yet; `news-0X0-*` figures belong to the post's version, so only the
# newest ones are still capturable and the rest are historical.
UNDECLARED_OWNERS = (
    ("feature-", "capturable"),
    ("wiki-", "capturable"),
    ("tutorial-", "capturable"),
    ("devlog", "capturable"),
    ("news-090-", "capturable"),
    ("news-0110-", "capturable"),
    ("catalog-", "capturable"),
    ("news-", "historical"),
    ("thumb-", "manual"),
    ("icon-", "manual"),
    ("banner", "manual"),
)


def png_dimensions(path):
    """Return (width, height) of a PNG by reading its IHDR, stdlib only."""
    with open(path, "rb") as handle:
        header = handle.read(24)
    if header[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"{path} is not a PNG")
    # A truncated file that still starts with the signature would make the
    # unpack below raise struct.error; surface it as a ValueError so the caller
    # can report it as a normal validation failure alongside the mis-sized ones.
    if len(header) < 24 or header[12:16] != b"IHDR":
        raise ValueError(f"{path} is a truncated or malformed PNG (no IHDR)")
    width, height = struct.unpack(">II", header[16:24])
    return width, height


def encode_png(width, height, pixels):
    """Encode a flat row-major RGBA buffer as 8-bit RGBA PNG file bytes.

    Deterministic (fixed filter byte, fixed zlib level), so a caller that
    regenerates an image can compare the bytes with a committed file -
    `scripts/gen-scenario-thumbnails.py --check` relies on that."""

    def chunk(tag, data):
        body = tag + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)

    # Prepend the per-row filter byte (0 = none).
    stride = width * 4
    raw = bytearray()
    for y in range(height):
        raw.append(0)
        raw.extend(pixels[y * stride:(y + 1) * stride])

    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr)
            + chunk(b"IDAT", zlib.compress(bytes(raw), 9)) + chunk(b"IEND", b""))


def write_png(path, width, height, pixels):
    """Write an 8-bit RGBA PNG from a flat bytes buffer (row-major RGBA)."""
    with open(path, "wb") as handle:
        handle.write(encode_png(width, height, pixels))


def decode_png(path):
    """Decode a non-interlaced 8-bit PNG to (width, height, channels, pixels).

    Stdlib only: walk the chunks for IHDR + IDAT, zlib-inflate the image data,
    and reverse the per-scanline filters. Handles colour type 2 (RGB, 3ch) and 6
    (RGBA, 4ch) at bit depth 8 - the shapes Bevy's `save_to_disk` writes and the
    icon encoder above produces. Anything else raises ValueError (surfaced as a
    normal validation failure, not a crash)."""
    with open(path, "rb") as handle:
        data = handle.read()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"{path} is not a PNG")

    width = height = channels = None
    idat = bytearray()
    pos = 8
    while pos + 8 <= len(data):
        (length,) = struct.unpack(">I", data[pos:pos + 4])
        tag = data[pos + 4:pos + 8]
        body = data[pos + 8:pos + 8 + length]
        pos += 12 + length  # length(4) + tag(4) + body + crc(4)
        if tag == b"IHDR":
            if len(body) < 13:
                raise ValueError(f"{path}: truncated IHDR chunk")
            w, h, bit_depth, color_type, _comp, _filt, interlace = struct.unpack(">IIBBBBB", body[:13])
            if bit_depth != 8 or color_type not in (2, 6) or interlace != 0:
                raise ValueError(
                    f"{path}: unsupported PNG (bit_depth={bit_depth}, "
                    f"color_type={color_type}, interlace={interlace}); "
                    "expected 8-bit RGB/RGBA non-interlaced")
            width, height, channels = w, h, (3 if color_type == 2 else 4)
        elif tag == b"IDAT":
            idat += body
        elif tag == b"IEND":
            break

    if width is None:
        raise ValueError(f"{path}: no IHDR chunk")

    try:
        raw = zlib.decompress(bytes(idat))
    except zlib.error as error:
        # Keep the "report, don't crash" contract of png_dimensions: a corrupt
        # IDAT stream is a validation failure, not an uncaught crash.
        raise ValueError(f"{path}: corrupt PNG image data ({error})")
    stride = width * channels
    if len(raw) != (stride + 1) * height:
        raise ValueError(f"{path}: inflated size {len(raw)} != expected {(stride + 1) * height}")

    # Reverse the per-scanline filters (PNG spec 9.2). Each output byte is
    # reconstructed from the raw byte plus predictors: a = byte `channels` to the
    # left (0 at the row start), b = byte above, c = byte above-left.
    out = bytearray(stride * height)
    prev = bytearray(stride)
    src = 0
    for y in range(height):
        ftype = raw[src]
        src += 1
        line = raw[src:src + stride]
        src += stride
        row = out[y * stride:(y + 1) * stride]
        if ftype == 0:
            row[:] = line
        elif ftype == 1:  # Sub
            for i in range(stride):
                a = row[i - channels] if i >= channels else 0
                row[i] = (line[i] + a) & 0xFF
        elif ftype == 2:  # Up
            for i in range(stride):
                row[i] = (line[i] + prev[i]) & 0xFF
        elif ftype == 3:  # Average
            for i in range(stride):
                a = row[i - channels] if i >= channels else 0
                row[i] = (line[i] + ((a + prev[i]) >> 1)) & 0xFF
        elif ftype == 4:  # Paeth
            for i in range(stride):
                a = row[i - channels] if i >= channels else 0
                b = prev[i]
                c = prev[i - channels] if i >= channels else 0
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pr = a if pa <= pb and pa <= pc else (b if pb <= pc else c)
                row[i] = (line[i] + pr) & 0xFF
        else:
            raise ValueError(f"{path}: unknown filter type {ftype} on row {y}")
        out[y * stride:(y + 1) * stride] = row
        prev = row
    return width, height, channels, out


def resize_box(pixels, sw, sh, channels, dw, dh):
    """Area-average (box) resample to (dw, dh). Each destination pixel averages
    the source pixels its cell covers - clean for the integer downscales here
    (1920->960 is exactly 2 source columns per destination column)."""
    out = bytearray(dw * dh * channels)
    # Source column span for each destination column, precomputed once.
    x_spans = [(dx * sw // dw, max((dx + 1) * sw // dw, dx * sw // dw + 1)) for dx in range(dw)]
    for dy in range(dh):
        y0 = dy * sh // dh
        y1 = max((dy + 1) * sh // dh, y0 + 1)
        for dx in range(dw):
            x0, x1 = x_spans[dx]
            acc = [0] * channels
            count = 0
            for sy in range(y0, y1):
                base = sy * sw * channels
                for sx in range(x0, x1):
                    off = base + sx * channels
                    for c in range(channels):
                        acc[c] += pixels[off + c]
                    count += 1
            dst = (dy * dw + dx) * channels
            for c in range(channels):
                out[dst + c] = acc[c] // count
    return out


def compose_triptych(sources, out_w, out_h):
    """Build three edge-to-edge vertical crops on an opaque RGBA canvas."""
    panel_w = out_w // 3
    out = bytearray(b"\x00\x00\x00\xff" * (out_w * out_h))
    for panel, (path, focus) in enumerate(sources):
        sw, sh, channels, pixels = decode_png(path)
        scale = max(panel_w / sw, out_h / sh)
        draw_w = max(1, round(sw * scale))
        draw_h = max(1, round(sh * scale))
        tile = (
            pixels
            if (draw_w, draw_h) == (sw, sh)
            else resize_box(pixels, sw, sh, channels, draw_w, draw_h)
        )
        crop_x = round(focus * draw_w - panel_w / 2)
        crop_x = max(0, min(crop_x, draw_w - panel_w))
        crop_y = max(0, (draw_h - out_h) // 2)
        for y in range(out_h):
            src_row = ((crop_y + y) * draw_w + crop_x) * channels
            dst_row = (y * out_w + panel * panel_w) * 4
            for x in range(panel_w):
                s = src_row + x * channels
                d = dst_row + x * 4
                out[d:d + 3] = tile[s:s + 3]
                out[d + 3] = 255
    for boundary in (panel_w, panel_w * 2):
        for x in (boundary - 1, boundary):
            for y in range(out_h):
                d = (y * out_w + x) * 4
                out[d:d + 4] = bytes((0, 112, 58, 255))
    return out


def compose_side_by_side(left_path, right_path, out_w, out_h):
    """Build an opaque-black RGBA `out_w`x`out_h` buffer with `left_path` in the
    left half and `right_path` in the right half. Each source is scaled to
    *contain* its half (aspect preserved) and centered, so nothing is distorted
    or cropped; the leftover margin is black - which blends into these
    space-black frames rather than reading as a letterbox. Sources may be RGB or
    RGBA; the result is opaque RGBA for `write_png`."""
    half_w = out_w // 2
    out = bytearray(b"\x00\x00\x00\xff" * (out_w * out_h))  # opaque black canvas
    for tile_index, path in enumerate((left_path, right_path)):
        sw, sh, channels, pixels = decode_png(path)
        scale = min(half_w / sw, out_h / sh)
        draw_w = max(1, round(sw * scale))
        draw_h = max(1, round(sh * scale))
        tile = resize_box(pixels, sw, sh, channels, draw_w, draw_h)
        x_offset = tile_index * half_w + (half_w - draw_w) // 2
        y_offset = (out_h - draw_h) // 2
        for y in range(draw_h):
            src_row = y * draw_w * channels
            dst_row = ((y_offset + y) * out_w + x_offset) * 4
            for x in range(draw_w):
                s = src_row + x * channels
                d = dst_row + x * 4
                out[d] = tile[s]
                out[d + 1] = tile[s + 1]
                out[d + 2] = tile[s + 2]
                out[d + 3] = 255
    return out


class Canvas:
    """A tiny RGBA raster with the few fill primitives the icons need."""

    def __init__(self, size, background=(0, 0, 0, 0)):
        self.size = size
        self.px = bytearray(background * (size * size))

    def _set(self, x, y, color):
        if 0 <= x < self.size and 0 <= y < self.size:
            i = (y * self.size + x) * 4
            r, g, b = color
            self.px[i:i + 4] = bytes((r, g, b, 255))

    def rect(self, x0, y0, x1, y1, color):
        for y in range(y0, y1):
            for x in range(x0, x1):
                self._set(x, y, color)

    def rounded_rect(self, x0, y0, x1, y1, radius, color):
        for y in range(y0, y1):
            for x in range(x0, x1):
                cx = min(max(x, x0 + radius), x1 - 1 - radius)
                cy = min(max(y, y0 + radius), y1 - 1 - radius)
                if (x - cx) ** 2 + (y - cy) ** 2 <= radius * radius:
                    self._set(x, y, color)

    def circle(self, cx, cy, radius, color):
        for y in range(cy - radius, cy + radius + 1):
            for x in range(cx - radius, cx + radius + 1):
                if (x - cx) ** 2 + (y - cy) ** 2 <= radius * radius:
                    self._set(x, y, color)

    def triangle_down(self, cx, top_y, half_w, height, color):
        for row in range(height):
            span = int(half_w * (1 - row / height))
            y = top_y + row
            for x in range(cx - span, cx + span + 1):
                self._set(x, y, color)

    def bytes(self):
        return bytes(self.px)


def draw_icon(section, accent):
    """A flat 44x44 diagram glyph per section: a rounded accent tile with a
    simple white mark that reads at icon size."""
    c = Canvas(ICON_SIZE)
    white = (0xF2, 0xF4, 0xF7)
    dark = (0x10, 0x14, 0x1C)
    c.rounded_rect(2, 2, 42, 42, 8, accent)

    if section == "hull":
        # A layered plate.
        c.rounded_rect(10, 12, 34, 32, 5, white)
        c.rounded_rect(14, 16, 30, 28, 3, accent)
    elif section == "controller":
        # A chip: square body with pins.
        c.rect(15, 15, 29, 29, white)
        c.rect(19, 19, 25, 25, dark)
        for x in (12, 30):
            c.rect(x, 18, x + 2, 26, white)
        for y in (12, 30):
            c.rect(18, y, 26, y + 2, white)
    elif section == "thruster":
        # A nozzle with a flame.
        c.rect(17, 10, 27, 24, white)
        c.triangle_down(22, 24, 8, 12, white)
    elif section == "turret":
        # A base with a raised barrel.
        c.circle(22, 30, 8, white)
        c.rect(19, 10, 25, 30, white)
    elif section == "torpedo-bay":
        # A tube with a torpedo.
        c.rounded_rect(9, 18, 35, 26, 4, white)
        c.circle(30, 22, 3, accent)
    elif section == "railgun":
        # Two rails off a breech block, the charge bolt partway up the bore.
        c.rect(6, 15, 13, 29, white)
        c.rect(13, 17, 40, 20, white)
        c.rect(13, 24, 40, 27, white)
        c.circle(27, 22, 3, white)
    elif section == "docking":
        # A collar seen down its own axis: a rim, then an open bore.
        c.circle(22, 22, 14, white)
        c.circle(22, 22, 9, accent)
        c.circle(22, 22, 5, dark)
    return c.bytes()


def process_group(entries, kind, stage_dir, expect_aspect):
    """Validate + copy each present staged file; report pending/failed."""
    copied, pending, failed = [], [], []
    held = []
    for name, example in entries:
        if frozen(name):
            held.append(name)
            continue
        src = os.path.join(stage_dir, name)
        if not os.path.exists(src):
            pending.append((name, example))
            continue
        try:
            width, height = png_dimensions(src)
        except ValueError as error:
            failed.append((name, str(error)))
            continue
        if expect_aspect is not None:
            aspect = width / height
            if abs(aspect - FIGURE_ASPECT) > ASPECT_TOLERANCE:
                failed.append((name, f"{width}x{height} is not 16:9"))
                continue
        shutil.copyfile(src, os.path.join(WEB_ASSETS, name))
        copied.append((name, width, height))

    print(f"\n{kind}:")
    for name, w, h in copied:
        print(f"  copied  {name}  ({w}x{h})")
    for name, example in pending:
        hint = f" (run {example})" if example else " (no capture example yet)"
        print(f"  pending {name}{hint}")
    for name in held:
        print(f"  frozen  {name} (shipped with its post; NOVA_UNFREEZE to re-cut)")
    return copied, pending, failed


def build_composites(stage_dir):
    """Generate each COMPOSITES entry side by side from two already-copied
    figures, unless a distinct capture for the composite name was staged (then it
    wins, like an alias). Returns (built, pending, failed)."""
    print("\nComposites (built from two figures):")
    built, pending, failed = [], [], []
    out_w, out_h = COMPOSITE_SIZE
    for name, left, right in COMPOSITES:
        if frozen(name):
            print(f"  frozen  {name} (shipped with its post)")
            continue
        staged = os.path.join(stage_dir, name)
        if os.path.exists(staged):
            # A distinct capture was staged; validate + copy it, it wins.
            try:
                width, height = png_dimensions(staged)
            except ValueError as error:
                failed.append((name, str(error)))
                continue
            if abs(width / height - FIGURE_ASPECT) > ASPECT_TOLERANCE:
                failed.append((name, f"{width}x{height} is not 16:9"))
                continue
            shutil.copyfile(staged, os.path.join(WEB_ASSETS, name))
            print(f"  captured {name}  ({width}x{height}, staged capture wins)")
            built.append(name)
            continue

        sources = [(left, os.path.join(WEB_ASSETS, left)), (right, os.path.join(WEB_ASSETS, right))]
        missing = [src for src, path in sources if not os.path.exists(path)]
        if missing:
            print(f"  pending {name} (sources not available: {', '.join(missing)})")
            pending.append((name, None))
            continue
        try:
            pixels = compose_side_by_side(sources[0][1], sources[1][1], out_w, out_h)
        except ValueError as error:
            failed.append((name, str(error)))
            continue
        write_png(os.path.join(WEB_ASSETS, name), out_w, out_h, pixels)
        print(f"  built   {name}  ({out_w}x{out_h}) <- {left} | {right}")
        built.append(name)
    return built, pending, failed


def build_triptychs(stage_dir):
    """Generate deterministic three-panel scenario strips."""
    print("\nTriptychs (built from three figures):")
    built, pending, failed = [], [], []
    out_w, out_h = COMPOSITE_SIZE
    for name, *panels in TRIPTYCHS:
        if frozen(name):
            print(f"  frozen  {name} (shipped with its post)")
            continue
        staged = os.path.join(stage_dir, name)
        if os.path.exists(staged):
            shutil.copyfile(staged, os.path.join(WEB_ASSETS, name))
            built.append(name)
            continue
        sources = [(os.path.join(WEB_ASSETS, source), focus) for source, focus in panels]
        missing = [
            source
            for source, _ in panels
            if not os.path.exists(os.path.join(WEB_ASSETS, source))
        ]
        if missing:
            print(f"  pending {name} (sources not available: {', '.join(missing)})")
            pending.append((name, None))
            continue
        try:
            pixels = compose_triptych(sources, out_w, out_h)
        except ValueError as error:
            failed.append((name, str(error)))
            continue
        write_png(os.path.join(WEB_ASSETS, name), out_w, out_h, pixels)
        labels = " | ".join(source for source, _ in panels)
        print(f"  built   {name}  ({out_w}x{out_h}) <- {labels}")
        built.append(name)
    return built, pending, failed


def crop_window(pixels, sw, channels, window):
    """Cut `window` = (x, y, w, h) out of a row-major buffer `sw` pixels wide."""
    x, y, w, h = window
    row_bytes = w * channels
    out = bytearray(h * row_bytes)
    for row in range(h):
        src = ((y + row) * sw + x) * channels
        out[row * row_bytes:(row + 1) * row_bytes] = pixels[src:src + row_bytes]
    return out


def opaque_rgba(pixels, channels):
    """An opaque RGBA copy of an RGB or RGBA buffer, the shape `write_png` takes."""
    if channels == 4:
        out = bytearray(pixels)
        out[3::4] = b"\xff" * (len(out) // 4)
        return out
    out = bytearray(len(pixels) // 3 * 4)
    out[0::4] = pixels[0::3]
    out[1::4] = pixels[1::3]
    out[2::4] = pixels[2::3]
    out[3::4] = b"\xff" * (len(out) // 4)
    return out


def build_cuts(stage_dir):
    """Cut each CUTS window out of its staged frame."""
    print("\nCuts (a 16:9 window of a staged bench frame):")
    built, pending, failed = [], [], []
    for name, source, _producer, window in CUTS:
        if frozen(name):
            print(f"  frozen  {name} (shipped with its post)")
            continue
        source_path = os.path.join(stage_dir, source)
        if not os.path.exists(source_path):
            print(f"  pending {name} (source {source} not staged)")
            pending.append((name, None))
            continue
        x, y, w, h = window
        if abs(w / h - FIGURE_ASPECT) > ASPECT_TOLERANCE:
            failed.append((name, f"window {w}x{h} is not 16:9"))
            continue
        try:
            sw, sh, channels, pixels = decode_png(source_path)
        except ValueError as error:
            failed.append((name, str(error)))
            continue
        if x < 0 or y < 0 or x + w > sw or y + h > sh:
            failed.append((name, f"window {window} leaves the {sw}x{sh} frame"))
            continue
        cut = opaque_rgba(crop_window(pixels, sw, channels, window), channels)
        write_png(os.path.join(WEB_ASSETS, name), w, h, cut)
        print(f"  cut     {name}  ({w}x{h}) <- {source} at ({x}, {y})")
        built.append(name)
    return built, pending, failed


def self_test():
    """Round-trip synthetic images through decode/resize/compose so the codec is
    checkable without any GPU-captured asset. Exercises all five PNG row filters
    (the risky reconstruction logic) for both RGB and RGBA."""
    import tempfile

    def make_pixels(w, h, ch):
        px = bytearray(w * h * ch)
        for y in range(h):
            for x in range(w):
                i = (y * w + x) * ch
                px[i] = (x * 7 + y * 3) & 0xFF
                px[i + 1] = (x * 13 + y * 5) & 0xFF
                px[i + 2] = (x * 3 + y * 11) & 0xFF
                if ch == 4:
                    px[i + 3] = (x + y) & 0xFF
        return bytes(px)

    def encode_filtered(w, h, ch, px, ftype):
        """Emit a PNG whose every row uses filter `ftype` (forward transform), so
        decode_png's reverse of that filter is what gets tested."""
        stride = w * ch
        raw = bytearray()
        prev = bytes(stride)
        for y in range(h):
            line = px[y * stride:(y + 1) * stride]
            filt = bytearray(stride)
            for i in range(stride):
                a = line[i - ch] if i >= ch else 0
                b = prev[i]
                c = prev[i - ch] if i >= ch else 0
                if ftype == 0:
                    pred = 0
                elif ftype == 1:
                    pred = a
                elif ftype == 2:
                    pred = b
                elif ftype == 3:
                    pred = (a + b) >> 1
                else:
                    p = a + b - c
                    pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                    pred = a if pa <= pb and pa <= pc else (b if pb <= pc else c)
                filt[i] = (line[i] - pred) & 0xFF
            raw.append(ftype)
            raw.extend(filt)
            prev = line
        color_type = 2 if ch == 3 else 6

        def chunk(tag, data):
            body = tag + data
            return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)

        ihdr = struct.pack(">IIBBBBB", w, h, 8, color_type, 0, 0, 0)
        return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr)
                + chunk(b"IDAT", zlib.compress(bytes(raw), 9)) + chunk(b"IEND", b""))

    tmp = tempfile.mkdtemp()
    for ch in (3, 4):
        px = make_pixels(9, 7, ch)
        for ftype in range(5):
            path = os.path.join(tmp, f"t_{ch}_{ftype}.png")
            with open(path, "wb") as handle:
                handle.write(encode_filtered(9, 7, ch, px, ftype))
            w, h, dch, dec = decode_png(path)
            assert (w, h, dch) == (9, 7, ch), f"decode shape wrong for filter {ftype} ch {ch}"
            assert bytes(dec) == px, f"decode mismatch for filter {ftype} ch {ch}"

    # Box resample: a solid 4x2 halves to a 2x2 of the same colour (averaging
    # equal values is a no-op), and a 2x1 of [0,0,0]/[200,200,200] averages to 100.
    solid = bytes([10, 20, 30] * (4 * 2))
    assert bytes(resize_box(solid, 4, 2, 3, 2, 2)) == bytes([10, 20, 30] * (2 * 2)), "resize solid"
    two = bytes([0, 0, 0, 200, 200, 200])
    assert bytes(resize_box(two, 2, 1, 3, 1, 1)) == bytes([100, 100, 100]), "resize average"

    # Compose (no letterbox): two 2x2 tiles into 4x2 fill their halves exactly
    # (each contains its 2x2 half at scale 1) -> left half red, right half blue.
    red = os.path.join(tmp, "red.png")
    blue = os.path.join(tmp, "blue.png")
    write_png(red, 2, 2, bytes([220, 0, 0, 255] * 4))
    write_png(blue, 2, 2, bytes([0, 0, 220, 255] * 4))
    comp = compose_side_by_side(red, blue, 4, 2)
    assert comp[0:4] == bytes([220, 0, 0, 255]) and comp[8:12] == bytes([0, 0, 220, 255]), "compose halves"

    # Compose (letterbox): the same 2x2 tiles into a 4x4 canvas contain to 2x2 and
    # centre vertically (y_offset=1), so row 0 is the black bar and row 1 is the
    # image. Proves the aspect-preserving pad path.
    comp2 = compose_side_by_side(red, blue, 4, 4)
    assert comp2[0:4] == bytes([0, 0, 0, 255]), "compose top row is black bar"
    row1_left = comp2[(1 * 4 + 0) * 4:(1 * 4 + 0) * 4 + 4]
    row1_right = comp2[(1 * 4 + 2) * 4:(1 * 4 + 2) * 4 + 4]
    assert row1_left == bytes([220, 0, 0, 255]) and row1_right == bytes([0, 0, 220, 255]), "compose letterbox row"

    triptych = compose_triptych([(red, 0.5), (blue, 0.5), (red, 0.5)], 12, 2)
    assert triptych[0:4] == bytes([220, 0, 0, 255]), "triptych left panel"
    assert triptych[20:24] == bytes([0, 0, 220, 255]), "triptych centre panel"
    assert triptych[40:44] == bytes([220, 0, 0, 255]), "triptych right panel"

    shutil.rmtree(tmp, ignore_errors=True)
    print("self-test OK: decode filters 0-4, resize, side-by-side, triptych")
    report_self_test()


def manifest_owners():
    """{web name -> (owner class, producer description, expect_16_9)} for every
    asset the manifest declares."""
    declared = {}
    for name, example in FIGURES:
        declared[name] = ("capturable", example or "(no producer yet)", True)
    for name, example in THUMBNAILS:
        declared[name] = ("manual", example or "(hand-made art)", True)
    for name, left, right in COMPOSITES:
        declared[name] = ("capturable", f"composite of {left} + {right}", True)
    for name, *panels in TRIPTYCHS:
        sources = " + ".join(source for source, _ in panels)
        declared[name] = ("capturable", f"triptych of {sources}", True)
    for name, source in ALIASES.items():
        declared[name] = ("capturable", f"alias of {source}", True)
    for name, source, producer, _window in CUTS:
        declared[name] = ("capturable", f"cut of {source} ({producer})", True)
    for name, _section, _accent in ICONS:
        declared[name] = ("manual", "(generated icon)", False)
    return declared


def scan_references(web_src):
    """Every `assets/<image>` name the site references, read from the site itself
    rather than a hand list, so a new page reference lands on the worklist
    instead of silently 404ing."""
    found = set()
    for root, _dirs, files in os.walk(web_src):
        if os.path.abspath(root).startswith(os.path.abspath(WEB_ASSETS)):
            continue  # the destination folder is the answer, not a reference
        for filename in files:
            if not filename.endswith(SCAN_SUFFIXES):
                continue
            with open(os.path.join(root, filename), encoding="utf-8", errors="replace") as handle:
                found.update(ASSET_REF.findall(handle.read()))
    return found


def classify(name, declared):
    """(owner class, producer description) for one referenced name."""
    if name in declared:
        owner, producer, _aspect = declared[name]
        return owner, producer
    for prefix, owner in UNDECLARED_OWNERS:
        if name.startswith(prefix):
            return owner, "(no manifest slot)"
    return "unclassified", "(no manifest slot)"


def coverage_rows(references, declared, shipped):
    """The advisory worklist: one (owner, name, producer, status) row per
    reference that is missing or the wrong shape. `shipped` maps a shipped asset
    name to its (width, height), or None when the size could not be read."""
    rows = []
    for name in sorted(references):
        owner, producer = classify(name, declared)
        if name not in shipped:
            rows.append((owner, name, producer, "MISSING - not shipped"))
            continue
        size = shipped[name]
        # Site figures are 16:9; authored art (icons, banner, post cards drawn by
        # hand) is whatever shape it is, so only figure-shaped assets are judged.
        expect_16_9 = declared[name][2] if name in declared else owner != "manual"
        if size is None:
            rows.append((owner, name, producer, "UNREADABLE - not a valid PNG"))
        elif expect_16_9 and abs(size[0] / size[1] - FIGURE_ASPECT) > ASPECT_TOLERANCE:
            rows.append((owner, name, producer, f"WRONG SHAPE - {size[0]}x{size[1]} is not 16:9"))
    return rows


def shipped_sizes(assets_dir):
    """{asset name -> (width, height) or None} for every shipped image."""
    sizes = {}
    for name in sorted(os.listdir(assets_dir)):
        if not name.endswith((".png", ".jpg", ".jpeg", ".gif", ".webp")):
            continue
        try:
            sizes[name] = png_dimensions(os.path.join(assets_dir, name))
        except (ValueError, OSError):
            sizes[name] = None
    return sizes


def scenario_thumbnail_rows():
    """[(scenario id, path)] for every picker thumbnail still on generated art.

    The GAME's half of the same worklist. Scenario thumbnails are `manual` -
    real per-scenario art is authored, never captured -
    so until it lands `scripts/gen-scenario-thumbnails.py` writes a deterministic
    placeholder at the path. That determinism is also how the two are told
    apart with no marker file: a file that still matches a fresh render is a
    placeholder; real art dropped at the same path stops matching and drops off
    this list. Advisory, like everything else in the report.

    Returns [] if the generator cannot be loaded - the report never fails."""
    try:
        spec = importlib.util.spec_from_file_location(
            "gen_scenario_thumbnails",
            os.path.join(REPO_ROOT, "scripts", "gen-scenario-thumbnails.py"))
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
    except (OSError, ImportError):
        return []
    return [
        (scenario_id, rel)
        for scenario_id, title, rel in module.SCENARIOS
        if module.is_generated_placeholder(scenario_id, title, os.path.join(REPO_ROOT, rel))
    ]


def registered_examples():
    """Every `[[example]]` name in the workspace manifest, or None if unreadable.

    Read rather than listed: a producer column is only worth having if what is
    written in it is checked against the examples cargo can actually run."""
    try:
        with open(os.path.join(REPO_ROOT, "Cargo.toml"), encoding="utf-8") as handle:
            manifest = handle.read()
    except OSError:
        return None
    names = set()
    for block in manifest.split("[[example]]")[1:]:
        found = re.search(r'^\s*name\s*=\s*"([^"]+)"', block, re.MULTILINE)
        if found:
            names.add(found.group(1))
    return names or None


def check_producers():
    """Refuse to run at all if a table names a producer no capture could use.

    The producer columns are why `capture-web-shots.sh` keeps no example list
    of its own, so a name that has stopped answering `cargo run --example` has
    to stop the sweep HERE - at manifest read, in a second - and not at the end
    of a capture that regenerated nothing and said so in a count. The CUTS rows
    are what this exists for: a cut source is staged by its own producer and by
    nothing else, so a blank or stale column there leaves four shipped news
    figures with no way to make them again."""
    problems = [
        f"CUTS row {name} names no producer for its source {source}"
        for name, source, producer, _window in CUTS
        if not producer
    ]
    registered = registered_examples()
    if registered is not None:
        rows = [("FIGURES", name, producer) for name, producer in FIGURES]
        rows += [("CUTS", name, producer) for name, _source, producer, _w in CUTS]
        problems += [
            f"{table} row {name} names producer {producer!r}, which is no [[example]] in Cargo.toml"
            for table, name, producer in rows
            if producer and producer not in registered
        ]
    if problems:
        for problem in problems:
            print(f"!! {problem}", file=sys.stderr)
        sys.exit("the capture flow reads its producers from these tables - fix them first")


def producers():
    """Print each capture example the manifest names, once, in manifest order.

    The capture flow reads its example list from HERE rather than from a
    hand-kept shell array: a figure whose producer was renamed then fails to
    be captured loudly, instead of quietly staying whatever was last copied
    into web/src/assets. Every table that names a producer is walked - FIGURES
    for the shots that ship as they are, CUTS for the bench frames a news
    figure is cut out of. A source named by neither is a figure nothing can
    make again."""
    seen = []
    for _name, example in FIGURES:
        if example and example not in seen:
            seen.append(example)
    for _name, _source, example, _window in CUTS:
        if example and example not in seen:
            seen.append(example)
    for example in seen:
        print(example)


def report(stage_dir):
    """Print the advisory coverage worklist. Runs no capture, never fails."""
    declared = manifest_owners()
    references = scan_references(WEB_SRC)
    shipped = shipped_sizes(WEB_ASSETS)
    rows = coverage_rows(references, declared, shipped)

    print(f"Coverage report: {len(references)} image reference(s) under web/src, "
          f"{len(shipped)} shipped asset(s).\n")
    if rows:
        width = max(len(name) for _o, name, _p, _s in rows)
        producer_width = max(len(producer) for _o, _n, producer, _s in rows)
        for owner, name, producer, status in sorted(rows, key=lambda row: (OWNERS.index(row[0]) if row[0] in OWNERS else len(OWNERS), row[1])):
            print(f"  {owner:<12} {name:<{width}}  {producer:<{producer_width}}  {status}")
    else:
        print("  every referenced image is shipped and correctly shaped.")

    # Names the site never asks for, and staged captures the manifest does not
    # know about: the same worklist, from the other direction.
    unreferenced = sorted(set(shipped) - references)
    if unreferenced:
        print("\nShipped but never referenced by the site:")
        for name in unreferenced:
            print(f"  {name}")
    if os.path.isdir(stage_dir):
        undeclared = sorted(
            name for name in os.listdir(stage_dir)
            if name.endswith(".png") and name not in declared)
        if undeclared:
            print(f"\nStaged in {stage_dir} but not in the manifest:")
            for name in undeclared:
                print(f"  {name}")

    scenario_rows = scenario_thumbnail_rows()
    if scenario_rows:
        print("\nScenario picker thumbnails still on generated placeholder art:")
        width = max(len(rel) for _s, rel in scenario_rows)
        for scenario_id, rel in scenario_rows:
            print(f"  {'manual':<12} {rel:<{width}}  {scenario_id}")

    counts = {owner: sum(1 for row in rows if row[0] == owner) for owner in OWNERS}
    unclassified = len(rows) - sum(counts.values())
    tail = f", {unclassified} unclassified" if unclassified else ""
    print(f"\n{len(rows)} outstanding: "
          + ", ".join(f"{counts[owner]} {owner}" for owner in OWNERS) + tail
          + f"; {len(scenario_rows)} scenario thumbnail(s) awaiting real art (manual)"
          + "  (advisory - exit 0)")


def report_self_test():
    """Classification is rule-driven, so check the rules on a synthetic manifest:
    every reference gets an owner, and only the gaps become rows."""
    declared = {
        "feature-hud.png": ("capturable", "screenshot_combat_hud", True),
        "thumb-news-0.9.0.png": ("manual", "(hand-made art)", True),
        "icon-hull.png": ("manual", "(generated icon)", False),
    }
    references = {
        "feature-hud.png",        # shipped, 16:9 -> resolved
        "thumb-news-0.9.0.png",   # missing, manual
        "icon-hull.png",          # shipped, 44x44, not 16:9 but not expected to be
        "wiki-settings.png",      # undeclared game render -> capturable
        "news-030-torpedo-blast.png",  # undeclared old post figure -> historical
        "banner.png",             # undeclared authored art -> manual
        "feature-editor.png",     # shipped but wrong shape
    }
    shipped = {
        "feature-hud.png": (1920, 1080),
        "icon-hull.png": (44, 44),
        "feature-editor.png": (1920, 1000),
    }
    for name in references:
        owner, _producer = classify(name, declared)
        assert owner in OWNERS, f"{name} classified {owner}"
    rows = {name: (owner, status) for owner, name, _producer, status in coverage_rows(references, declared, shipped)}
    assert "feature-hud.png" not in rows, "a shipped, correctly shaped figure is not outstanding"
    assert "icon-hull.png" not in rows, "a 44x44 icon is not judged against 16:9"
    assert rows["thumb-news-0.9.0.png"] == ("manual", "MISSING - not shipped"), rows["thumb-news-0.9.0.png"]
    assert rows["wiki-settings.png"][0] == "capturable", rows["wiki-settings.png"]
    assert rows["news-030-torpedo-blast.png"][0] == "historical", rows["news-030-torpedo-blast.png"]
    assert rows["banner.png"][0] == "manual", rows["banner.png"]
    assert rows["feature-editor.png"][1].startswith("WRONG SHAPE"), rows["feature-editor.png"]
    print("self-test OK: coverage report classifies every reference and lists only the gaps")


def main():
    parser = argparse.ArgumentParser(description="Package captured screenshots into web/src/assets.")
    parser.add_argument("--stage-dir", default=DEFAULT_STAGE,
                        help=f"where the capture examples wrote the PNGs (default {DEFAULT_STAGE})")
    parser.add_argument("--no-icons", action="store_true", help="skip generating the section icons")
    parser.add_argument("--self-test", action="store_true",
                        help="round-trip synthetic images through the PNG codec and exit")
    parser.add_argument("--report", action="store_true",
                        help="print the advisory image coverage worklist and exit 0 (copies nothing)")
    parser.add_argument("--producers", action="store_true",
                        help="print the capture examples the manifest names, one per line, and exit")
    args = parser.parse_args()
    check_producers()

    if args.self_test:
        self_test()
        return

    if args.producers:
        producers()
        return

    if args.report:
        if not os.path.isdir(WEB_ASSETS):
            sys.exit(f"web assets dir not found: {WEB_ASSETS}")
        report(args.stage_dir)
        return

    if not os.path.isdir(WEB_ASSETS):
        sys.exit(f"web assets dir not found: {WEB_ASSETS}")
    os.makedirs(args.stage_dir, exist_ok=True)

    all_failed = []
    fig = process_group(FIGURES, "Figures", args.stage_dir, FIGURE_ASPECT)
    all_failed += fig[2]
    thumb = process_group(THUMBNAILS, "Thumbnails", args.stage_dir, FIGURE_ASPECT)
    all_failed += thumb[2]

    # A name can be staged by a producer and yet live only in ALIASES - it has
    # no FIGURES row, so neither pass above has seen it. Without this the alias
    # loop's "a distinct capture exists" guard skips it on the strength of a
    # capture nothing installed, and the shot is silently discarded: the run
    # prints no line for the name at all, and NOVA_UNFREEZE on it does nothing.
    handled = {name for name, _ in FIGURES} | {name for name, _ in THUMBNAILS}
    alias_only = [
        (alias, None)
        for alias in ALIASES
        if alias not in handled
        and os.path.exists(os.path.join(args.stage_dir, alias))
    ]
    if alias_only:
        extra = process_group(
            alias_only, "Alias-only captures", args.stage_dir, FIGURE_ASPECT
        )
        all_failed += extra[2]
        handled |= {name for name, _ in alias_only}

    # Wiki mechanic pages reuse a captured shot of the same subject, unless a
    # distinct capture for them was staged (then that already won, above).
    print("\nAliases (wiki pages reusing a captured shot):")
    aliased = 0
    for alias, source in ALIASES.items():
        if alias in handled and os.path.exists(os.path.join(args.stage_dir, alias)):
            continue  # a distinct capture exists; a process_group pass took it
        if frozen(alias):
            print(f"  frozen  {alias} (shipped with its post)")
            continue
        source_path = os.path.join(WEB_ASSETS, source)
        if os.path.exists(source_path):
            shutil.copyfile(source_path, os.path.join(WEB_ASSETS, alias))
            print(f"  alias   {alias}  <- {source}")
            aliased += 1
        else:
            print(f"  pending {alias} (source {source} not available)")

    # Composites are built from figures copied above (their sources must already
    # be in web/src/assets), so this runs after the figure pass.
    comp = build_composites(args.stage_dir)
    all_failed += comp[2]
    triptych = build_triptychs(args.stage_dir)
    all_failed += triptych[2]
    cuts = build_cuts(args.stage_dir)
    all_failed += cuts[2]

    if not args.no_icons:
        print("\nIcons (generated 44x44):")
        for name, section, accent in ICONS:
            pixels = draw_icon(section, accent)
            write_png(os.path.join(WEB_ASSETS, name), ICON_SIZE, ICON_SIZE, pixels)
            print(f"  wrote   {name}")

    copied_count = (
        len(fig[0]) + len(thumb[0]) + aliased + len(comp[0]) + len(triptych[0])
        + len(cuts[0])
    )
    pending_count = (
        len(fig[1]) + len(thumb[1]) + len(comp[1]) + len(triptych[1]) + len(cuts[1])
    )
    print(f"\nDone: {copied_count} screenshot(s) copied/built, "
          f"{0 if args.no_icons else len(ICONS)} icon(s) generated, "
          f"{pending_count} screenshot(s) still pending.")

    if all_failed:
        print("\nFAILED (present but wrong shape):", file=sys.stderr)
        for name, why in all_failed:
            print(f"  {name}: {why}", file=sys.stderr)
        sys.exit(1)


if __name__ == "__main__":
    main()
