#!/usr/bin/env bash
# Capture the docs site's webm loops: build the loop_* capture examples, run
# them armed under Xvfb, and package the encoded webms + a manifest into the
# site's asset tree.
#
# The loops are authored as capture examples in the one capture idiom
# (`nova_autopilot::loops`): each example records its own frames between its
# `loop_start`/`loop_end` steps and encodes `<loop>.webm` into NOVA_CAPTURE_DIR
# itself, so this script only stages, runs, validates and copies - the same
# division of labour as the stills (examples shoot, gen-web-screenshots.py
# packages).
#
#     nix develop -c scripts/capture-web-media.sh [outdir]
#
# Output: <outdir>/<loop>.webm plus a manifest.txt naming the commit and, per
# file, the producing example, duration and size. Default outdir is the
# shipped asset location, web/src/assets/loops.
#
# Requires: cargo, ffmpeg, ffprobe, xvfb-run (all in the flake devshell). The
# capture needs a software Vulkan (lavapipe/llvmpipe) behind the Xvfb display.
# Set NOVA_REUSE_STAGE=1 to repackage a completed target/loop-shots capture set.
# Set NOVA_NEWS_0160_ONLY=1 to capture only the v0.16.0 post's loops for the
# final release candidate; the rules are beside news_0160_only below.
# Run it before scripts/gen-web-screenshots.py: it cuts the STILL_CUTS stills
# into that script's stage.
#
# The run is mod-free and setting-free: NOVA_MODDING_CACHE_ROOT and
# NOVA_CONFIG_ROOT are pointed at empty directories, so neither an installed
# mod nor a saved preference can dress the ships the site shows.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

OUT="${1:-web/src/assets/loops}"
mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"

STAGE="${CARGO_TARGET_DIR:-target}/loop-shots"
mkdir -p "$STAGE"
STAGE="$(cd "$STAGE" && pwd)"

# The site shows MAINLINE, from a clean install. Two of the developer's own
# directories would otherwise leak into the frame: the data directory, whose
# installed mods merge live at load (a box with The Ledger installed reskins
# the fleet these loops are of), and the config directory, which carries the
# saved enabled-mod set and the graphics settings. Both are pointed at empty
# directories of our own, so the run sees base and the shipped defaults
# whatever the host has.
SANDBOX="${CARGO_TARGET_DIR:-target}/capture-home"
mkdir -p "$SANDBOX/data/mods" "$SANDBOX/config"
SANDBOX="$(cd "$SANDBOX" && pwd)"
export NOVA_MODDING_CACHE_ROOT="$SANDBOX/data"
export NOVA_CONFIG_ROOT="$SANDBOX/config"

# The sandbox is not write-only: a producer that changes the enabled-mod set
# SAVES it, and the next producer to run reads it back. `screenshot_scenario_picker`
# enables the example mod on purpose - its whole subject is a campaign folded
# under a header - and every shot taken after it then wore the example mod's
# hull override. So base-only is re-stamped before each producer rather than
# seeded once.
base_only_mods() {
    printf '["base"]' >"$SANDBOX/config/enabled_mods.ron"
}

for tool in cargo ffmpeg ffprobe xvfb-run; do
    command -v "$tool" >/dev/null || {
        echo "!! $tool not on PATH (run inside \`nix develop\`)" >&2
        exit 1
    }
done

# The loop producers and the loop each writes. The optional third field is the
# producer's argument string; the optional fourth is a space-separated list of
# environment assignments for that composition.
#   example|loop|args|environment
# The arena's two loops name a STYLE per side: AMBER flies armoured plate,
# ONYX salvage. Both are shipped base styles, and a named look is what makes
# the two sides read apart at knife range, where the team chevrons are the only
# other thing telling them apart.
LOOPS=(
    "wfc_arena|hero-wfc-duel|--ship amber:base/armoured --ship onyx:base/salvage|"
    "wfc_arena|landing-wfc-2v2|--ship amber:base/armoured --ship amber:base/armoured --ship onyx:base/salvage --ship onyx:base/salvage|"
    "loop_torpedo_blast|torpedo-blast||"
    "loop_spine_cut|spine-cut||"
    "loop_goto_arrival|goto-arrival||"
    "loop_goto_standoff|news-0130-goto-standoff||"
    "loop_player_flight|landing-player-flight||"
    "loop_derived_skin|news-0110-derived-skin||"
    "loop_round_types|news-0110-round-types||"
    "system_torpedo_launch|loop-section-torpedo-bay||"
    "system_torpedo_launch|news-0110-torpedo-types||"
    "stress_point_defense|loop-section-turret||NOVA_STRESS_PD_MOUNTS=4 NOVA_STRESS_PD_BAYS=4 NOVA_STRESS_PD_VIEW=lanes"
    "loop_turret_stow|loop-section-turret-stow||"
    "loop_cockpit|landing-cockpit||"
    "loop_command_shell|command-shell-open||"
    "screenshot_flip_burn|loop-section-controller||"
    "screenshot_radar_lock|lock-dwell||"
    "screenshot_editor|landing-editor-build||"
    "screenshot_editor|news-0110-editor-skin||"
    "screenshot_damage_levels|loop-section-hull||"
    "screenshot_editor|news-0120-editor-events||"
    "loop_vfx_range|vfx-range||"
    "loop_vfx_range|vfx-cold-launch||"
    "loop_damage_sequence|landing-damage-sequence||"
    "screenshot_railgun|loop-section-railgun||NOVA_RAILGUN_AFTERMATH=0.5"
    "screenshot_railgun|loop-section-railgun-live||NOVA_RAILGUN_LIVE=1 NOVA_RAILGUN_AFTERMATH=2.0"
    "lesson_dock_envelope|loop-section-docking||NOVA_DOCK_WEB_LOOP=1"
    "screenshot_mining_beam|loop-section-mining-beam||"
    "mine_and_sell|loop-section-cargo-intake||"
    "lesson_cargo|loop-section-cargo-jettison||NOVA_CARGO_WEB_LOOP=1"
    "railgun_wake_bench|news-0130-railgun-wake||NOVA_WAKE_LOOP=1"
    "stress_hull_collapse|news-0130-hull-collapse||NOVA_COLLAPSE_LOOP=1"
    "system_lock_line_of_sight|news-0130-lock-occlusion||NOVA_SIGHT_LOOP=1"
    "loop_hull_generate|news-0130-hull-generate||"
    "loop_helm_orders|news-0130-helm-orders||"
    # The v0.15.0 post. One loop_world_start session writes both of its loops,
    # but each tuple runs its producer on its own, as system_torpedo_launch does.
    "loop_world_start|news-0150-release-lead||"
    "loop_world_start|news-0150-sector-streaming||"
    "screenshot_interface|news-0150-tab-interface||"
    "loop_docked_helm|news-0150-docked-helm||"
    "loop_rcs_magazine|news-0150-rcs-magazine||"
    "loop_predicted_path|news-0150-predicted-path||"
    # The v0.16.0 news post uses pinned release-specific scenes; do not alias
    # living footage into a frozen news name.
    "news_0160_release_lead|news-0160-release-lead||"
    "news_0160_world_setup|news-0160-world-setup||"
    "news_0160_refit_catalogue|news-0160-refit-catalogue||"
    "news_0160_chart_view|news-0160-chart-view||"
    # The station loop waits for orbital phase; its step deadlines sum to
    # 1620 s, so the outer backstop must not mask a named step failure.
    "news_0160_station_orbit|news-0160-station-orbit||NOVA_AUTOPILOT_DEADLINE=1800"
    # Each escort tuple runs the producer, which writes both loops; the leg is
    # real flight, so the completion backstop, counted in play seconds on an
    # armed run, is raised.
    "news_0160_escort_ambush|news-0160-escort-ambush||NOVA_AUTOPILOT_DEADLINE=1800"
    "news_0160_escort_ambush|news-0160-escort-done||NOVA_AUTOPILOT_DEADLINE=1800"
    # The v0.17.0 post: Q and E roll the warship, then Shift + X matches a
    # hauler on an orbit.
    "news_0170_match_roll|news-0170-match-roll||"
    # The v0.18.0 post. The dock clamp is the approach the station docking
    # walk appends to its three claims.
    "system_station_docking|news-0180-dock-clamp||"
    # The pickup tick is the cargo lesson's own flown pickup, recorded from
    # the intake reaching the canister until the tick line leaves the HUD.
    "lesson_cargo|news-0180-pickup-tick||NOVA_CARGO_PICKUP_LOOP=1"
    # A slug landing on a raider at a tenth of game speed, on a range yawed
    # off world -Z.
    "news_0180_railgun_impact|news-0180-railgun-impact||"
    # One Dart from a fixture hull's bay, from the cold launch to the run.
    "news_0180_dart_torpedo|news-0180-dart-torpedo||"
    # The v0.19.0 post. The station buy walk, after its Confirm, records the
    # Switch onto the bought station.
    "station_own_sandbox|news-0190-switch-station||NOVA_STATION_LOOP=1"
    # The station's miner on its Mine job, the camera posed off the miner.
    "station_fleet_sandbox|news-0190-station-miner||NOVA_MINER_LOOP=1"
    # A distress hail asked for with a debug key, held on its comms card and
    # chip. A still taken inside the loop left the drain on a lost readback.
    "encounter_sandbox|news-0190-hail||NOVA_HAIL_LOOP=1"
    # Tab over flight, then M through the nine panes, over the owned-station
    # cast of the Ships and Stations sandbox.
    "ships_stations_sandbox|news-0190-tab-tour||NOVA_TABS_LOOP=1"
    # A stranded ship's SOS from its last seconds to the dock.
    "sos_rescue_sandbox|news-0190-sos-rescue||NOVA_SOS_LOOP=1"
    # Real PDC fire carving a shipped-size rock.
    "carve_asteroids|news-0190-pdc-carve||NOVA_CARVE_LOOP=1"
)

# A second name for footage already captured above, when a second producer
# would only record the same thing again.
#
# A `news-` name is always a LEAF: it may be an alias destination, never a
# source, and no page outside its own post may show it (web/tests/
# assets.test.js holds that end). The reason is that a news loop is frozen -
# it records what one release looked like and is never re-cut - so anything
# sourcing from it inherits a freeze it did not ask for. Three wiki section
# loops used to, and would have broken silently the day their post's entry
# was retired.
#   destination|source|producer
ALIASES=(
    "loop-section-thruster|landing-player-flight|loop_player_flight"
    "news-0110-release-lead|spine-cut|loop_spine_cut"
    "news-0110-spine-cut|spine-cut|loop_spine_cut"
    "news-0110-parts-gallery|landing-editor-build|screenshot_editor"
    "news-0110-damage-levels|loop-section-hull|screenshot_damage_levels"
    "news-0110-point-defense|loop-section-turret|stress_point_defense"
    "news-0120-release-lead|landing-editor-build|screenshot_editor"
    "news-0120-point-defense|loop-section-turret|stress_point_defense"
    "news-0120-blast|torpedo-blast|loop_torpedo_blast"
    "news-0120-cold-launch|vfx-cold-launch|loop_vfx_range"
    "news-0120-vfx-range|vfx-range|loop_vfx_range"
    # The v0.13.0 post. Interim: the lead and the duel both read the arena
    # hero until the post gets a lead cut of its own; the cladding figure
    # reads the landing damage sequence, which sheds plates since 615b239c.
    "news-0130-release-lead|hero-wfc-duel|wfc_arena"
    "news-0130-block-duel|hero-wfc-duel|wfc_arena"
    "news-0130-railgun-commit|loop-section-railgun|screenshot_railgun"
    "news-0130-railgun-corridor|loop-section-railgun-live|screenshot_railgun"
    "news-0130-pdc-stow|loop-section-turret-stow|loop_turret_stow"
    "news-0130-bay-iris|loop-section-torpedo-bay|system_torpedo_launch"
    "news-0130-cladding|landing-damage-sequence|loop_damage_sequence"
    "news-0130-command-shell|command-shell-open|loop_command_shell"
    "news-0130-torpedo-blast|torpedo-blast|loop_torpedo_blast"
    # The v0.15.0 post freezes the wiki section loops of the two new sections.
    "news-0150-mining-beam|loop-section-mining-beam|screenshot_mining_beam"
    "news-0150-intake-pickup|loop-section-cargo-intake|mine_and_sell"
    # The v0.17.0 post freezes the living torpedo blast: trail, shell, kill.
    "news-0170-torpedo-blast|torpedo-blast|loop_torpedo_blast"
)

for alias in "${ALIASES[@]}"; do
    IFS='|' read -r destination source _ <<<"$alias"
    [[ "$source" != news-* ]] || {
        echo "!! alias ${destination} sources ${source}: a news loop is frozen," \
            "so nothing may derive from it - point it at the living loop" >&2
        exit 1
    }
done

# Loops a page asks for that NO producer can record yet, and why. Listed rather
# than left out, so a full pass NAMES the gap instead of leaving a page's
# placeholder unexplained - the same rule the pending stills follow in
# scripts/gen-web-screenshots.py. A pending row is captured by nothing and
# packaged into nothing; it only reports. Empty: every loop a page asks for has
# a producer.
#   loop|why
PENDING=()

# Per-file budget, bytes. The encode targets 2-3 MB (LOOP_CRF in
# nova_autopilot::loops); a loop over budget FAILS the run - re-cut it or
# raise the CRF, do not ship it heavy.
MAX_BYTES=$((3 * 1024 * 1024))

# Stills cut out of a packaged loop, for a card no producer shoots on its own.
# A full run cuts from "$OUT/<loop>.webm"; the news-only pass cuts from its
# validated stage before shipping. Both write into the STILLS stage, never
# the site: scripts/gen-web-screenshots.py copies it from there through its own
# frozen gate. So this script runs BEFORE that one.
#   loop|seconds|still
STILL_CUTS=(
    "news-0150-release-lead|4.1|thumb-news-0.15.0.png"
    # The inspected GOTO frame shows the ship and cyan guide at card size;
    # the small job-chip text is for the full loop, not the thumbnail.
    # Recheck against the final release-candidate capture.
    "news-0160-release-lead|12.0|thumb-news-0.16.0.png"
    # The clamped pair under the DOCKED notice, both sleeves out.
    "news-0180-dock-clamp|5.0|thumb-news-0.18.0.png"
    # The bought station halfway through the pull back: the station, the
    # player's ship at its port and a rock either side still read at card
    # size.
    "news-0190-switch-station|2.3|thumb-news-0.19.0.png"
)
SHOTS="${CARGO_TARGET_DIR:-target}/shots"
mkdir -p "$SHOTS"

cut_still() {
    local loop seconds still source="${2:-$OUT}"
    IFS='|' read -r loop seconds still <<<"$1"
    [[ -s "$source/${loop}.webm" ]] || {
        echo "!! ${still} is cut from ${loop}.webm, which is not in ${source}" >&2
        exit 1
    }
    rm -f "$SHOTS/${still}"
    ffmpeg -v error -y -ss "$seconds" -i "$source/${loop}.webm" -frames:v 1 "$SHOTS/${still}"
    # ffmpeg exits 0 and writes nothing when the seek lands past the end.
    [[ -s "$SHOTS/${still}" ]] || {
        echo "!! ${still}: no frame at ${seconds}s of ${loop}.webm" >&2
        exit 1
    }
    echo ">> ${still}: frame at ${seconds}s of ${loop}.webm -> ${SHOTS}"
}

# NOVA_UNFREEZE is described beside is_frozen below.
unfrozen_by_env() {
    local loop="$1" prefix unfrozen
    IFS=',' read -r -a unfrozen <<<"${NOVA_UNFREEZE:-}"
    for prefix in "${unfrozen[@]}"; do
        [[ -n "$prefix" && "$loop" == "$prefix"* ]] && return 0
    done
    return 1
}

# NOVA_NEWS_0160_ONLY=1 is the final release-candidate pass for the v0.16.0
# post: it captures the `news-0160-` LOOPS rows and nothing else. Each
# producer is built and run ONCE - news_0160_escort_ambush writes both of its
# loops in one session - and every loop must then be freshly staged, 1280x720
# and within budget before anything reaches $OUT. A shipped `news-0160-` loop
# is frozen: the pass refuses to start unless NOVA_UNFREEZE re-opens it.
#
# The manifest must already hold a full run's rows, and they stay byte for
# byte: its top header dates them, not this pass. The v0.16.0 rows go after
# them under their own `# news-0160 group:` header naming the commit they were
# built from. A re-opened re-cut replaces the previous group, and only a group
# of exactly that header followed by the same rows; any other shape fails.
NEWS_0160_PREFIX=news-0160-
NEWS_0160_LOOPS=7
NEWS_0160_HEADER="# news-0160 group:"

case "${NOVA_NEWS_0160_ONLY:-0}" in
    0 | 1) ;;
    *)
        echo "!! NOVA_NEWS_0160_ONLY=${NOVA_NEWS_0160_ONLY} - use 0 or 1" >&2
        exit 1
        ;;
esac

news_0160_only() {
    local manifest="$OUT/manifest.txt" commit pair example loop arg_string env_string
    local headers rows header_line="" want got file duration width height bytes cut built_head dirty
    local -a loops=() producers=() build=() run_args=() run_env=() cargo_args=() shipped=() packaged=()
    local -A producer_of=() producer_args=() producer_env=()

    [[ "${NOVA_REUSE_STAGE:-0}" != "1" ]] || {
        echo "!! NOVA_NEWS_0160_ONLY=1 needs fresh captures - unset NOVA_REUSE_STAGE" >&2
        exit 1
    }

    for pair in "${LOOPS[@]}"; do
        IFS='|' read -r example loop arg_string env_string <<<"$pair"
        [[ "$loop" == "$NEWS_0160_PREFIX"* ]] || continue
        loops+=("$loop")
        producer_of[$loop]="$example"
        if [[ -v "producer_args[$example]" ]]; then
            # One run serves every row of a producer, so the rows must agree
            # on the composition that run records.
            [[ "${producer_args[$example]}" == "$arg_string" && "${producer_env[$example]}" == "$env_string" ]] || {
                echo "!! ${example} rows disagree on arguments or environment - one run cannot serve them" >&2
                exit 1
            }
        else
            producers+=("$example")
            producer_args[$example]="$arg_string"
            producer_env[$example]="$env_string"
        fi
    done
    [[ "${#loops[@]}" -eq "$NEWS_0160_LOOPS" ]] || {
        echo "!! LOOPS has ${#loops[@]} ${NEWS_0160_PREFIX} rows, expected ${NEWS_0160_LOOPS}" >&2
        exit 1
    }

    # Everything that can refuse the pass is checked before the first build.
    [[ -s "$manifest" ]] || {
        echo "!! ${manifest} is missing or empty - the v0.16.0 rows extend a full run's manifest" >&2
        exit 1
    }
    [[ -z "$(tail -c 1 "$manifest")" ]] || {
        echo "!! ${manifest} does not end in a newline - appending would join its last row" >&2
        exit 1
    }
    for loop in "${loops[@]}"; do
        [[ ! -e "$OUT/${loop}.webm" ]] || unfrozen_by_env "$loop" || shipped+=("${loop}.webm")
    done
    [[ "${#shipped[@]}" -eq 0 ]] || {
        echo "!! ${shipped[*]} already shipped in ${OUT} and news loops are frozen - set NOVA_UNFREEZE=news-0160 to re-cut" >&2
        exit 1
    }
    headers="$(grep -c "^${NEWS_0160_HEADER}" "$manifest" || true)"
    rows="$(grep -c "^${NEWS_0160_PREFIX}" "$manifest" || true)"
    if [[ "$headers" -ne 0 || "$rows" -ne 0 ]]; then
        for loop in "${loops[@]}"; do
            unfrozen_by_env "$loop" || {
                echo "!! ${manifest} already lists the v0.16.0 group - set NOVA_UNFREEZE=news-0160 to re-cut" >&2
                exit 1
            }
        done
        want="$(printf '%s.webm\n' "${loops[@]}" | sort)"
        if [[ "$headers" -eq 1 && "$rows" -eq "$NEWS_0160_LOOPS" ]]; then
            header_line="$(grep -n "^${NEWS_0160_HEADER}" "$manifest" | cut -d: -f1)"
            got="$(sed -n "$((header_line + 1)),$((header_line + NEWS_0160_LOOPS))p" "$manifest" | cut -f1 | sort)"
        fi
        [[ -n "$header_line" && "$got" == "$want" ]] || {
            echo "!! ${manifest} has ${headers} v0.16.0 header(s) and ${rows} ${NEWS_0160_PREFIX} row(s), not one group" \
                "of the ${NEWS_0160_LOOPS} loops - repair it by hand" >&2
            exit 1
        }
    fi
    # The group header names the commit the producers are built from, so that
    # commit must hold every byte the build reads: a tracked or untracked change
    # refuses the pass.
    dirty="$(git status --porcelain --untracked-files=all)"
    [[ -z "$dirty" ]] || {
        echo "!! the worktree has changes the v0.16.0 group header could not name - commit or remove them:" >&2
        echo "$dirty" >&2
        exit 1
    }
    built_head="$(git rev-parse HEAD)"
    commit="$(git rev-parse --short HEAD) on $(git rev-parse --abbrev-ref HEAD)"

    for example in "${producers[@]}"; do
        build+=(--example "$example")
    done
    echo ">> building the v0.16.0 loop producers..."
    cargo build --features debug "${build[@]}"

    # A loop left in the stage by an earlier pass must not stand in for one
    # this pass failed to record.
    for loop in "${loops[@]}"; do
        rm -f "$STAGE/${loop}.webm"
    done
    for example in "${producers[@]}"; do
        read -r -a run_args <<<"${producer_args[$example]}"
        read -r -a run_env <<<"${producer_env[$example]}"
        cargo_args=(run --features debug --example "$example")
        [[ "${#run_args[@]}" -eq 0 ]] || cargo_args+=(-- "${run_args[@]}")
        echo ">> ${example}: capturing under Xvfb..."
        base_only_mods
        env -u WAYLAND_DISPLAY "${run_env[@]}" NOVA_AUTOPILOT=1 NOVA_CAPTURE=1 NOVA_CAPTURE_DIR="$STAGE" \
            xvfb-run -a -s "-screen 0 1920x1080x24" \
            cargo "${cargo_args[@]}"
    done

    for loop in "${loops[@]}"; do
        file="$STAGE/${loop}.webm"
        [[ -s "$file" ]] || {
            echo "!! ${producer_of[$loop]} exited cleanly but ${loop}.webm is not in ${STAGE}" >&2
            exit 1
        }
        duration="$(ffprobe -v error -show_entries format=duration -of default=nw=1:nk=1 "$file")"
        width="$(ffprobe -v error -select_streams v:0 -show_entries stream=width -of default=nw=1:nk=1 "$file")"
        height="$(ffprobe -v error -select_streams v:0 -show_entries stream=height -of default=nw=1:nk=1 "$file")"
        bytes="$(stat -c%s "$file")"
        [[ "$width" == "1280" && "$height" == "720" ]] || {
            echo "!! ${loop}.webm is ${width}x${height}, expected 1280x720" >&2
            exit 1
        }
        [[ "$bytes" -le "$MAX_BYTES" ]] || {
            echo "!! ${loop}.webm is ${bytes} bytes (budget ${MAX_BYTES}) - re-cut the loop or raise LOOP_CRF" >&2
            exit 1
        }
        packaged+=("$(printf '%s\t%s\t%.1f\t%s\t%s' \
            "${loop}.webm" "${producer_of[$loop]}" "$duration" "$bytes" fresh)")
        echo ">> ${loop}.webm: ${duration%.*}s, ${bytes} bytes (${producer_of[$loop]}, fresh)"
    done

    # A long pass can outlive the checkout it started from. Recheck before the
    # first write to $OUT, so a moved or edited tree ships nothing.
    [[ "$(git rev-parse HEAD)" == "$built_head" ]] || {
        echo "!! HEAD moved from ${built_head} during the pass - the loops were not built from it; nothing shipped" >&2
        exit 1
    }
    dirty="$(git status --porcelain --untracked-files=all)"
    [[ -z "$dirty" ]] || {
        echo "!! the worktree changed during the pass; nothing shipped:" >&2
        echo "$dirty" >&2
        exit 1
    }

    for cut in "${STILL_CUTS[@]}"; do
        if [[ "$cut" == "$NEWS_0160_PREFIX"* ]]; then
            cut_still "$cut" "$STAGE"
        fi
    done

    if [[ -n "$header_line" ]]; then
        sed "${header_line},$((header_line + NEWS_0160_LOOPS))d" "$manifest" >"${manifest}.next"
    else
        cp "$manifest" "${manifest}.next"
    fi
    {
        echo "${NEWS_0160_HEADER} the ${NEWS_0160_LOOPS} rows below were built at commit ${commit};" \
            "the rows above keep the commit in the top header"
        printf '%s\n' "${packaged[@]}"
    } >>"${manifest}.next"
    for loop in "${loops[@]}"; do
        cp "$STAGE/${loop}.webm" "$OUT/${loop}.webm"
    done
    mv "${manifest}.next" "$manifest"

    echo ">> ${NEWS_0160_LOOPS} v0.16.0 loop(s) in ${OUT}; manifest.txt keeps every other row"
}

if [[ "${NOVA_NEWS_0160_ONLY:-0}" == "1" ]]; then
    news_0160_only
    exit 0
fi

examples=()
for pair in "${LOOPS[@]}"; do
    IFS='|' read -r example _ _ <<<"$pair"
    examples+=(--example "$example")
done

echo ">> building the loop producers..."
cargo build --features debug "${examples[@]}"

for pair in "${LOOPS[@]}"; do
    IFS='|' read -r example loop arg_string env_string <<<"$pair"
    file="$STAGE/${loop}.webm"
    if [[ "${NOVA_REUSE_STAGE:-0}" == "1" && -s "$file" ]]; then
        echo ">> ${example}: reusing staged ${loop}"
        continue
    fi
    rm -f "$file"
    read -r -a run_args <<<"$arg_string"
    read -r -a run_env <<<"$env_string"

    echo ">> ${example}: capturing ${loop} under Xvfb..."
    base_only_mods
    # A fresh server per run (-a picks a free display). `cargo run` rather
    # than the built binary so the asset root resolves at the repo, the way
    # every capture flow runs. Each tuple runs independently because one
    # producer can select a different composition through its arguments.
    if [[ "${#run_args[@]}" -gt 0 ]]; then
        env -u WAYLAND_DISPLAY "${run_env[@]}" NOVA_AUTOPILOT=1 NOVA_CAPTURE=1 NOVA_CAPTURE_DIR="$STAGE" \
            xvfb-run -a -s "-screen 0 1920x1080x24" \
            cargo run --features debug --example "$example" -- "${run_args[@]}"
    else
        env -u WAYLAND_DISPLAY "${run_env[@]}" NOVA_AUTOPILOT=1 NOVA_CAPTURE=1 NOVA_CAPTURE_DIR="$STAGE" \
            xvfb-run -a -s "-screen 0 1920x1080x24" \
            cargo run --features debug --example "$example"
    fi

    [[ -s "$file" ]] || {
        echo "!! ${example} exited cleanly but ${loop}.webm is not in ${STAGE}" >&2
        exit 1
    }
done

for alias in "${ALIASES[@]}"; do
    IFS='|' read -r destination source _ <<<"$alias"
    cp "$STAGE/${source}.webm" "$STAGE/${destination}.webm"
done

# A shipped news loop is FROZEN, the same rule the stills packager applies
# (`frozen` in scripts/gen-web-screenshots.py). The living loops - the landing
# page, the wiki section pages - show what the game does now and are re-cut
# every cycle. A news loop is the evidence for what one release changed, so
# re-cutting it hands an old post footage of a game it was never about.
#
# The producers still RUN and still stage: an alias for the current cycle reads
# its source out of the stage, so skipping the run would break it. Only the
# copy into the shipped tree is held. NOVA_UNFREEZE takes a comma-separated
# prefix list to re-open the post being authored (`NOVA_UNFREEZE=news-0120`).
is_frozen() {
    local loop="$1"
    [[ "$loop" == news-* ]] || return 1
    [[ -s "$OUT/${loop}.webm" ]] || return 1
    ! unfrozen_by_env "$loop"
}

MANIFEST="$OUT/manifest.txt"
{
    echo "# captured at commit $(git rev-parse --short HEAD) on $(git rev-parse --abbrev-ref HEAD)"
    echo "# a frozen row shipped with an earlier post and predates that commit"
    echo "# file<TAB>example<TAB>duration_s<TAB>bytes<TAB>state"
} >"$MANIFEST"

package_loop() {
    local loop="$1" example="$2" file duration width height bytes state
    if is_frozen "$loop"; then
        file="$OUT/${loop}.webm"
        state=frozen
    else
        file="$STAGE/${loop}.webm"
        state=fresh
    fi
    duration="$(ffprobe -v error -show_entries format=duration -of default=nw=1:nk=1 "$file")"
    width="$(ffprobe -v error -select_streams v:0 -show_entries stream=width -of default=nw=1:nk=1 "$file")"
    height="$(ffprobe -v error -select_streams v:0 -show_entries stream=height -of default=nw=1:nk=1 "$file")"
    bytes="$(stat -c%s "$file")"

    [[ "$width" == "1280" && "$height" == "720" ]] || {
        echo "!! ${loop}.webm is ${width}x${height}, expected 1280x720" >&2
        exit 1
    }
    [[ "$bytes" -le "$MAX_BYTES" ]] || {
        echo "!! ${loop}.webm is ${bytes} bytes (budget ${MAX_BYTES}) - re-cut the loop or raise LOOP_CRF" >&2
        exit 1
    }

    if [[ "$state" == fresh ]]; then
        cp "$file" "$OUT/${loop}.webm"
    fi
    printf '%s\t%s\t%.1f\t%s\t%s\n' \
        "${loop}.webm" "$example" "$duration" "$bytes" "$state" >>"$MANIFEST"
    echo ">> ${loop}.webm: ${duration%.*}s, ${bytes} bytes (${example}, ${state})"
}

for pair in "${LOOPS[@]}"; do
    IFS='|' read -r example loop _ <<<"$pair"
    package_loop "$loop" "$example"
done
for alias in "${ALIASES[@]}"; do
    IFS='|' read -r loop _ example <<<"$alias"
    package_loop "$loop" "$example"
done

for slot in "${PENDING[@]}"; do
    IFS='|' read -r loop why <<<"$slot"
    printf '%s\t%s\t%s\t%s\t%s\n' "${loop}.webm" "-" "0.0" "0" "pending" >>"$MANIFEST"
    echo ">> ${loop}.webm: PENDING - ${why}"
done

# Loops cut OUTSIDE a producer and checked in as they are: a window of a bench
# movie (`bench play --record`), a split frame cut in content-machine. Nothing
# stages them, so a sweep only reads them back out of the shipped tree; they
# are news loops, so they are frozen by definition. The middle field names
# where the footage came from and stands in the manifest's example column.
#
# They face the SAME shape and budget gates a staged loop does. A producer
# writes 1280x720 because the profile says so; a hand-composed split is cut at
# whatever the editor was set to, and 1920x1080 is the natural size to reach
# for since that is what every producer shoots at. Nothing can restage an
# import, so the gate that catches it here is the only one there is.
#   loop|source|why
IMPORTED=(
    "news-0130-agent-run|bench-replay|cut from the recorded tutorial play in bench-runs/395a8f1b, wire lines overlaid from its audit"
    "news-0130-cinematic|bench-replay|the opening of the same play: the title card, the trainer held in frame, the handback"
    "news-0130-rcs-box|bench-replay|the same play's RCS lesson: the slide, then STOP"
    "news-0130-basic-training|bench-replay|the same play's GOTO leg: the card, the chip, the park, the card that follows"
    "news-0130-sections-before-after|loop_sections_compare|the left half is the content-machine v0.12.0 capsule scene sections-compare, composed by hand"
    "news-0130-belt-before-after|loop_belt_compare|the left half is the content-machine v0.12.0 capsule scene belt-compare, composed by hand"
    "news-0130-death-before-after|loop_death_compare|the left half is the content-machine v0.12.0 capsule scene death-compare, composed by hand"
    "news-0140-release-lead|content-machine-v0.14.0|dedicated release-lead capsule scene"
    "news-0140-newtonian-burn|content-machine-v0.14.0|dedicated Newtonian-burn capsule scene"
    "news-0140-ai-flight|content-machine-v0.14.0|dedicated AI-flight capsule scene"
    "news-0140-docking-approach|content-machine-v0.14.0|dedicated docking-approach capsule scene"
    "news-0140-useful-job|content-machine-v0.14.0|dedicated useful-job capsule scene"
    "news-0140-handbook|content-machine-v0.14.0|dedicated handbook capsule scene"
    "news-0140-editor-patches|content-machine-v0.14.0|dedicated editor-patches capsule scene"
    "news-0140-sensor-scale|content-machine-v0.14.0|dedicated sensor-scale capsule scene"
    "news-0140-torpedo-envelope|content-machine-v0.14.0|dedicated torpedo-envelope capsule scene"
    "news-0140-live-themes|content-machine-v0.14.0|dedicated live-themes capsule scene"
    "news-0140-carrier-collapse|content-machine-v0.14.0|dedicated carrier-collapse capsule scene"
    "news-0140-four-v-four|content-machine-v0.14.0|dedicated four-v-four capsule scene"
    "news-0170-goto-detour|system_goto_detour|the first 16 s of its goto-detour loop at twice speed, cut by hand with no audio"
)

package_import() {
    local loop="$1" source="$2" file duration width height bytes
    file="$OUT/${loop}.webm"
    [[ -s "$file" ]] || {
        echo "!! imported ${loop}.webm is not in ${OUT}: it is cut by hand, so nothing can restage it" >&2
        exit 1
    }
    duration="$(ffprobe -v error -show_entries format=duration -of default=nw=1:nk=1 "$file")"
    width="$(ffprobe -v error -select_streams v:0 -show_entries stream=width -of default=nw=1:nk=1 "$file")"
    height="$(ffprobe -v error -select_streams v:0 -show_entries stream=height -of default=nw=1:nk=1 "$file")"
    bytes="$(stat -c%s "$file")"
    [[ "$width" == "1280" && "$height" == "720" ]] || {
        echo "!! imported ${loop}.webm is ${width}x${height}, expected 1280x720 - re-cut the import" >&2
        exit 1
    }
    [[ "$bytes" -le "$MAX_BYTES" ]] || {
        echo "!! ${loop}.webm is ${bytes} bytes (budget ${MAX_BYTES}) - re-cut the import" >&2
        exit 1
    }
    printf '%s\t%s\t%.1f\t%s\t%s\n' \
        "${loop}.webm" "$source" "$duration" "$bytes" "frozen" >>"$MANIFEST"
    echo ">> ${loop}.webm: ${duration%.*}s, ${bytes} bytes (${source}, imported)"
}

for import in "${IMPORTED[@]}"; do
    IFS='|' read -r loop source _ <<<"$import"
    package_import "$loop" "$source"
done

for cut in "${STILL_CUTS[@]}"; do
    cut_still "$cut"
done

count=$((${#LOOPS[@]} + ${#ALIASES[@]} + ${#IMPORTED[@]}))
echo ">> ${count} loop(s) in ${OUT} (manifest.txt lists them)"
[[ "${#PENDING[@]}" -eq 0 ]] || echo ">> ${#PENDING[@]} loop(s) still pending a producer"
