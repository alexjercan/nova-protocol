#!/usr/bin/env bash
# Capture the training handbook's demonstrations: build their producers, run
# them armed under Xvfb, and package the result into the base bundle at
# assets/base/training/<lesson>.webp.
#
# A lesson's demonstration is REAL FOOTAGE of the game. The producers are
# ordinary capture examples in the one capture idiom
# (`nova_autopilot::loops`): a loop lesson records its own 4x5 sprite sheet and
# tiles it itself, a still lesson shoots a PNG, and this script only stages,
# validates and encodes - the same division of labour as the web loops
# (scripts/capture-web-media.sh) and the web stills
# (scripts/gen-web-screenshots.py).
#
# The staged capture is PNG because a capture should lose nothing; the file
# that SHIPS is WebP. A sheet whose cells are big enough to fill the Lessons
# pane is many times smaller as WebP, and the handbook carries one file per
# lesson.
#
#     nix develop -c scripts/capture-lesson-media.sh [lesson ...]
#
# With no arguments it captures every lesson that has a producer. Name lessons
# to capture only those. A lesson authored WITHOUT a producer keeps the placeholder art
# scripts/gen-lesson-media.py draws, which this never touches.
#
# Requires: cargo, ffmpeg, ffprobe, xvfb-run (all in the flake devshell). The
# capture needs a software Vulkan (lavapipe/llvmpipe) behind the Xvfb display.
#
# The run is mod-free and setting-free: NOVA_MODDING_CACHE_ROOT and
# NOVA_CONFIG_ROOT are pointed at empty directories, so neither an installed
# mod nor a saved preference can dress the ships the handbook shows.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

OUT="$ROOT/assets/base/training"
STAGE="${CARGO_TARGET_DIR:-target}/lesson-shots"
mkdir -p "$OUT" "$STAGE"
STAGE="$(cd "$STAGE" && pwd)"

# See scripts/capture-web-media.sh: the handbook shows MAINLINE from a clean
# install, so the developer's own data and config directories stay out of shot.
SANDBOX="${CARGO_TARGET_DIR:-target}/capture-home"
mkdir -p "$SANDBOX/data/mods" "$SANDBOX/config"
SANDBOX="$(cd "$SANDBOX" && pwd)"
export NOVA_MODDING_CACHE_ROOT="$SANDBOX/data"
export NOVA_CONFIG_ROOT="$SANDBOX/config"
printf '["base"]' >"$SANDBOX/config/enabled_mods.ron"

for tool in cargo ffmpeg ffprobe xvfb-run; do
    command -v "$tool" >/dev/null || {
        echo "!! $tool not on PATH (run inside \`nix develop\`)" >&2
        exit 1
    }
done

# The lesson producers, and what each one writes.
#
# `loop` is a 4x5 sheet the producer tiles itself; `still` is a single shot.
# Both arrive at the size they ship at, so this only checks the size and
# encodes. The lesson id IS the file name, in both cases, because that is the
# path the lesson authors.
#
# ONE PRODUCER MAY OWN SEVERAL LESSONS. A walk that has already opened a screen
# is the cheapest place to photograph the next one, so a row lists every lesson
# its example writes:
#   example|lesson:kind[,lesson:kind...]
#
# A lesson with a practice level is photographed IN that level: such a row gives
# `lesson_level` the level to win and, after `@`, the frame of the run to keep:
#   lesson_level --level base/practice_match@practice_match-4-1|start_hud:still
# `%` after the frame sets the interface scale of that run, for a lesson whose
# subject is too small to read in the Lessons pane at 100:
#   screenshot_key_hints@key-hints-stop%150|start_keys:still
# A loop comes from the same place. `--film TASK:SECONDS` takes the twenty
# frames that start that long after the task went up, and this script tiles them:
#   lesson_level --level base/practice_roll --film 1:12|flight_roll:loop
PRODUCERS=(
    "lesson_readouts|start_units:still"
    "lesson_level --level base/practice_match@practice_match-4-1|start_hud:still"
    "screenshot_key_hints@key-hints-stop%150|start_keys:still"
    "lesson_level --level base/practice_camera@practice_camera-1-1|start_messages:still"
    "lesson_start_pause|start_pause:still"
    "lesson_level --level base/practice_camera --film 1:6|flight_camera:loop"
    "lesson_flight_look|flight_velocity:loop"
    "lesson_level --level base/practice_thrusters --film 1:5.5|flight_thrusters:loop"
    "lesson_level --level base/practice_stop --film 2:5|flight_stop:loop"
    "lesson_level --level base/practice_goto --film 2:6|flight_goto:loop"
    "lesson_flight_well|flight_gravity:loop"
    "lesson_level --level base/practice_orbit --film 2:9|flight_orbit:loop"
    "lesson_level --level base/practice_roll --film 3:5.5|flight_roll:loop"
    "lesson_level --level base/practice_rcs --film 1:6|flight_rcs:loop"
    "lesson_level --level base/practice_match --film 2:4.8|flight_match:loop"
    "lesson_level --level base/practice_cancel --film 3:8|flight_cancel:loop"
    "lesson_level --level base/practice_refit@practice_refit-1-2|flight_ports:still"
    "lesson_level --level base/practice_dock --film 2:29.4|flight_dock:loop"
    "lesson_level --level base/practice_helm --film 3:8|flight_helm:loop"
    "lesson_level --level base/practice_ores@practice_ores-2-after-1|mining_why:still"
    "lesson_level --level base/practice_cut --film 2:16.5 --film-eye 170,50,40:0,0,-70|mining_cut:loop"
    "lesson_level --level base/practice_pickup --film 2:24.4 --film-eye 90,80,40:0,20,0|mining_pickup:loop"
    "lesson_level --level base/practice_ores@practice_ores-0-after-2|mining_ores:still"
    "lesson_level --level base/practice_neutral@practice_neutral-0-after-2|combat_markers:still"
    "lesson_level --level base/practice_neutral@practice_neutral-1-3|combat_weapons:still"
    "lesson_level --level base/practice_lock@practice_lock-1-after-2|combat_locks:still"
    "lesson_level --level base/practice_fire --film 2:6|combat_fire:loop"
    "lesson_level --level base/practice_lock --film 2:6.5|combat_lock:loop"
    "lesson_level --level base/practice_radar --film 1:6|combat_radar:loop"
    "lesson_level --level base/practice_neutral@practice_neutral-1-1|combat_neutral:still"
    "lesson_level --level base/practice_turrets --film 3:7.5|combat_turrets:loop"
    "lesson_level --level base/practice_reload --film 2:6.5|combat_reload:loop"
    "lesson_level --level base/practice_duel --film 2:9|combat_duel:loop"
    "lesson_combat_reach|combat_reaches:still"
    "lesson_level --level base/practice_duel --film 2:13|combat_enemies:loop"
    "lesson_level --level base/practice_damage --film 1:6.5|combat_damage:loop"
    "lesson_level --level base/practice_parts --film 3:6.5|combat_parts:loop"
    "lesson_level --level base/practice_cover --film 2:17|combat_cover:loop"
    "lesson_level --level base/practice_torpedo --film 3:7|combat_torpedo:loop"
    "lesson_level --level base/practice_warheads --film 2:8|combat_warheads:loop"
    "lesson_level --level base/practice_hands_off --film 1:29|combat_hands_off:loop"
    "lesson_level --level base/practice_railgun --film 1:13.4|combat_railgun:loop"
    "lesson_level --level base/practice_collapse --film 2:27.4|combat_collapse:loop"
    "lesson_editor|build_blocks:still,build_editor:still,build_place:loop,build_needs:still,build_doors:still,build_keys:still,build_numbers:still,build_crooked:still,build_spare:still"
    "lesson_editor --armed|build_guns:still"
    "lesson_level --level base/practice_heavy --film 2:8|build_heavy:loop"
    "lesson_level --level base/practice_long --film 2:8|build_long:loop"
    "lesson_build_generate|build_skin:loop,build_generate:loop"
    "lesson_level --level base/practice_test_flight --film 2:6|build_test_flight:loop"
    "lesson_level --level base/practice_map@practice_map-2-press0|map_open:still"
    "lesson_level --level base/practice_delivery@practice_delivery-1-press0|map_messages:still"
    "lesson_world|map_read:still,map_sectors:still,map_people:still,map_jobs:still,map_hail:still,map_goal:still,cargo_prices:still,cargo_storage:still,cargo_plan:still,cargo_ammo:still,cargo_contraband:still,hull_kit:still,hull_remove:still,hull_rebuild:still,research_tree:still,research_packs:still,research_queue:still,research_repeat:still,fleet_switch:still,station_money:still,station_jobs:still,station_control:still,faction_sides:still,faction_enemies:still,faction_friends:still,faction_rivals:still"
    "lesson_level --level base/practice_map@practice_map-2-press1|map_goto:still"
    "lesson_level --level base/practice_visit@practice_visit-2-3|map_visit:still"
    "lesson_level --level base/practice_delivery@practice_delivery-2-press0|map_delivery:still"
    "lesson_level --level base/practice_jettison@practice_jettison-2-press0|cargo_look:still"
    "lesson_level --level base/practice_jettison@practice_jettison-2-press2|cargo_jettison:still"
    "lesson_level --level base/practice_loot@practice_loot-2-press0|cargo_loot:still"
    "lesson_level --level base/practice_strip@practice_strip-2-1|cargo_strip:still"
    "lesson_level --level base/practice_market@practice_market-2-press1|cargo_market:still"
    "lesson_level --level base/practice_craft@practice_craft-1-press2|cargo_craft:still"
    "lesson_level --level base/practice_repair@practice_repair-2-press0|hull_read:still"
    "lesson_level --level base/practice_repair@practice_repair-2-press2|hull_repair:still"
    "lesson_level --level base/practice_rebind@practice_rebind-1-press2|hull_rebind:still"
    "lesson_level --level base/practice_refit@practice_refit-2-3|hull_add:still"
    "lesson_level --level base/practice_rescue@practice_rescue-1-1|hull_rescue:still"
    "lesson_level --level base/practice_research@practice_research-1-press2|research_run:still"
    "lesson_level --level base/practice_refurbish@practice_refurbish-0-after-2|fleet_refurbish:still"
    "lesson_level --level base/practice_hire@practice_hire-2-press1|fleet_hire:still"
    "lesson_level --level base/practice_orders@practice_orders-5-1|fleet_orders:still"
    "lesson_level --level base/practice_owner@practice_owner-2-press0|station_buy:still"
    "lesson_level --level base/practice_production@practice_production-3-press1|station_production:still"
    "lesson_level --level base/practice_peace@practice_peace-1-press1|faction_peace:still"
    "lesson_settings|settings_keys:still,settings_graphics:still,settings_audio:still,settings_interface:still,settings_messages:still,settings_world:still,settings_scenarios:still,settings_mods:still"
    "lesson_menu_mouse|settings_mouse:loop"
    "lesson_command|settings_console:loop,settings_cheats:still"
)

# What the authored lessons cut a sheet on
# (crates/nova_authoring/src/base_content/lessons/): 4x5 cells of 960x540.
# The game cuts by the AUTHORED grid, so a sheet of another size ships as
# frames cut in the wrong places rather than as a visible error.
SHEET_W=3840
SHEET_H=2700
# What a still lesson ships at: the capture window, kept whole.
STILL_W=1920
STILL_H=1080
# The WebP quality the handbook ships at. High enough that the starfield and
# the HUD type survive the encode, low enough that a sheet stays under the PNG
# it replaced by an order of magnitude.
QUALITY=88

wanted=("$@")
selected() {
    [[ "${#wanted[@]}" -eq 0 ]] && return 0
    local lesson="$1" name
    for name in "${wanted[@]}"; do
        [[ "$name" == "$lesson" ]] && return 0
    done
    return 1
}

# The lessons one row writes, as `lesson:kind` words.
row_lessons() {
    local row="$1"
    printf '%s' "${row#*|}" | tr ',' ' '
}

# Whether any lesson on this row was asked for.
row_selected() {
    local row="$1" pair
    for pair in $(row_lessons "$row"); do
        selected "${pair%%:*}" && return 0
    done
    return 1
}

examples=()
for row in "${PRODUCERS[@]}"; do
    IFS='|' read -r example _ <<<"$row"
    row_selected "$row" && examples+=(--example "${example%%[ @]*}")
done
[[ "${#examples[@]}" -gt 0 ]] || {
    echo "!! no producer for: $*" >&2
    exit 1
}

echo ">> building the lesson producers..."
cargo build --features debug "${examples[@]}"

dimensions() {
    ffprobe -v error -select_streams v:0 -show_entries stream=width,height \
        -of csv=p=0:s=x "$1"
}

# The staged PNG, as the WebP the handbook ships. `-preset picture` is libwebp's
# tuning for photographic content, which is what a capture of the game is.
encode() {
    ffmpeg -v error -y -i "$1" -c:v libwebp -quality "$QUALITY" \
        -preset picture -pix_fmt yuv420p "$2"
}

captured=0
for row in "${PRODUCERS[@]}"; do
    IFS='|' read -r example _ <<<"$row"
    row_selected "$row" || continue

    pairs="$(row_lessons "$row")"
    for pair in $pairs; do
        rm -f "$STAGE/${pair%%:*}.png"
    done
    # The frames of the last film would hide a gap in this one.
    rm -f "$STAGE"/film-[0-9][0-9].png
    # `example --flag value@frame%scale`: the arguments of the run, the frame of
    # it that is the lesson's still, and the interface scale it runs at.
    frame=""
    scale=100
    [[ "$example" == *@* ]] && frame="${example##*@}"
    if [[ "$frame" == *%* ]]; then
        scale="${frame##*%}"
        frame="${frame%%%*}"
    fi
    read -ra run <<<"${example%@*}"
    echo ">> ${example}: capturing under Xvfb..."
    # A fresh server per run (-a picks a free display). `cargo run` rather than
    # the built binary so the asset root resolves at the repo, the way every
    # capture flow runs.
    # The longest levels (ores, research) take more than the harness's 120 s.
    NOVA_AUTOPILOT=1 NOVA_AUTOPILOT_DEADLINE="${NOVA_AUTOPILOT_DEADLINE:-420}" \
        NOVA_CAPTURE=1 NOVA_CAPTURE_DIR="$STAGE" \
        NOVA_CAPTURE_UI_SCALE="$scale" \
        xvfb-run -a -s "-screen 0 1920x1080x24" \
        cargo run --features debug --example "${run[0]}" -- "${run[@]:1}"
    if [[ "$example" == *--film* ]]; then
        # One film is one loop: twenty frames, tiled on the lesson grid. ffmpeg
        # stops at a missing frame and leaves the other cells black.
        shot=("$STAGE"/film-[0-9][0-9].png)
        [[ "${#shot[@]}" -eq 20 ]] || {
            echo "!! ${example} left ${#shot[@]} of 20 film frames" >&2
            exit 1
        }
        ffmpeg -v error -y -framerate 10 -i "$STAGE/film-%02d.png" \
            -vf "scale=960:540:flags=lanczos,tile=4x5" -frames:v 1 \
            "$STAGE/${pairs%%:*}.png"
    fi
    if [[ -n "$frame" ]]; then
        mv "$STAGE/${frame}.png" "$STAGE/${pairs%%:*}.png"
    fi

    # Every lesson on the row, even one nobody asked for: a producer writes all
    # of its frames in one walk, so re-encoding the others costs a millisecond
    # and leaves the bundle consistent with the run that just happened.
    for pair in $pairs; do
        lesson="${pair%%:*}"
        kind="${pair##*:}"
        file="$STAGE/${lesson}.png"
        [[ -s "$file" ]] || {
            echo "!! ${example} exited cleanly but ${lesson}.png is not in ${STAGE}" >&2
            exit 1
        }

        size="$(dimensions "$file")"
        case "$kind" in
        loop)
            # The producer tiled it, so the size IS the contract with the lesson.
            [[ "$size" == "${SHEET_W}x${SHEET_H}" ]] || {
                echo "!! ${lesson}.png is ${size}, and the lesson cuts it as" \
                    "${SHEET_W}x${SHEET_H} - the cells would be cut in the wrong" \
                    "places" >&2
                exit 1
            }
            ;;
        still)
            # Shot at the capture window, which IS what a still ships at - there
            # is no grid to pay for, so nothing is gained by shrinking it.
            [[ "$size" == "${STILL_W}x${STILL_H}" ]] || {
                echo "!! ${lesson}.png is ${size}, and a still ships at" \
                    "${STILL_W}x${STILL_H}" >&2
                exit 1
            }
            ;;
        *)
            echo "!! ${lesson}: unknown kind '${kind}'" >&2
            exit 1
            ;;
        esac

        encode "$file" "$OUT/${lesson}.webp"
        echo ">> ${lesson}.webp: $(dimensions "$OUT/${lesson}.webp"), \
$(stat -c%s "$OUT/${lesson}.webp") bytes (${example}, ${kind})"
        captured=$((captured + 1))
    done
done

echo ">> ${captured} lesson demonstration(s) in ${OUT}"
echo ">> any lesson with no producer keeps its placeholder (scripts/gen-lesson-media.py)"
