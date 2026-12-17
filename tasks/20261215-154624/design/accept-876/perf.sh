#!/usr/bin/env bash
# #876 performance run: one windowed game run with the probe armed, on a
# private Xvfb with Lavapipe (CPU software Vulkan). Not a hardware GPU run.
# Usage: perf.sh <out-dir> <bin> <asset-root> <scenario-file> <scenario-id> <source-sha> [samply]
# The fixed loop is pinned to one step per frame (NOVA_PROBE_MAX_DELTA), so a
# frame reads its base cost, as docs/performance.md asks before comparing arms.
# Writes game.log (census, framecost, perf, rock build trace), the probe's
# <label>.json, census.json and frametime.csv, and audio-audit.txt. Lavapipe
# draws a frame in about 0.2 to 0.4 s, so the 120 s autopilot deadline is
# raised to 900 s. With
# `samply` the run is recorded by samply instead, for planet build samples.
set -u
out="$1"; bin="$2"; root="$3"; file="$4"; id="$5"; sha="$6"; mode="${7:-probe}"
kit="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$out"/{cfg,data,run,modcache,nova,home,probe}
chmod 700 "$out/run"
sha256sum "$bin" > "$out/binary.sha256"
envs=(
  HOME="$out/home" PATH="$PATH" LD_LIBRARY_PATH="${LD_LIBRARY_PATH:-}"
  DISPLAY="${VP_DISPLAY:?}"
  XDG_RUNTIME_DIR="$out/run" XDG_CONFIG_HOME="$out/cfg" XDG_DATA_HOME="$out/data"
  NOVA_CONFIG_ROOT="$out/nova" NOVA_MODDING_CACHE_ROOT="$out/modcache"
  BEVY_ASSET_ROOT="$root"
  NOVA_MUTE=1 ALSA_CONFIG_PATH="$kit/alsa-null.conf"
  PULSE_SERVER=unix:/nonexistent PIPEWIRE_REMOTE=/nonexistent
  VK_DRIVER_FILES="${VP_ICD:?}" VK_ICD_FILENAMES="$VP_ICD" WGPU_BACKEND=vulkan
  NOVA_AUTOPILOT=1 NOVA_AUTOPILOT_DEADLINE=900
  NOVA_PROBE=1 NOVA_PROBE_OUT="$out/probe" NOVA_PROBE_LABEL="$(basename "$out")"
  NOVA_PROBE_WARMUP=60 NOVA_PROBE_FRAMES=300 NOVA_PROBE_RES=1280x720
  NOVA_PROBE_PRESENT=immediate NOVA_PROBE_CENSUS_FRAME=90
  NOVA_PROBE_MAX_DELTA=0.015625 NOVA_PROBE_RENDER_DIAG=1 NOVA_PROBE_SHA="$sha"
  RUST_LOG="info,wgpu_core=warn,wgpu_hal=warn,naga=warn,nova_scenario::objects::asteroid=trace"
)
args=(--scenario-file "$file" --scenario "$id")
if [ "$mode" = samply ]; then
  env -i "${envs[@]}" samply record --save-only --unstable-presymbolicate \
    -o "$out/profile.json" -- "$bin" "${args[@]}" > "$out/game.log" 2>&1 &
else
  env -i "${envs[@]}" "$bin" "${args[@]}" > "$out/game.log" 2>&1 &
fi
pid=$!
echo "$pid" > "$out/launcher.pid"
# Audio audit: every 5 s, the owner's PipeWire clients whose process id is
# any process of this run.
while kill -0 "$pid" 2>/dev/null; do
  sleep 5
  pids=$(pgrep -P "$pid" | tr '\n' ' ')
  n=0
  for p in $pid $pids; do
    c=$(pw-dump 2>/dev/null | grep -c "\"application.process.id\": \"\\?$p\"\\?,")
    n=$((n + c))
  done
  echo "$(date +%T) owner pipewire clients with run pids ($pid $pids): $n" >> "$out/audio-audit.txt"
done
wait "$pid"
echo "exit=$?" >> "$out/game.log"
